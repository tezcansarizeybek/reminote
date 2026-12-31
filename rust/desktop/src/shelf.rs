//! The shelf: the last ten copied texts and pictures, kept in memory only, and screen snips. Both have
//! windows of their own and work without the main one.
use super::{Result, err, island, native, settings};
use serde_json::{Value, json};
use std::{
    collections::{HashSet, hash_map::DefaultHasher},
    hash::{Hash, Hasher},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow, async_runtime, ipc};

const MOST: usize = 10;
const LONGEST_TEXT: usize = 200_000;
const LARGEST_PICTURE: usize = 60_000_000;
const SIZE: (f64, f64) = (420., 580.);

enum Content {
    Text(String),
    /// An encoded picture with its type.
    Picture(&'static str, Arc<Vec<u8>>),
}
struct Item {
    id: u64,
    /// The same thing copied again moves up instead of coming twice.
    hash: u64,
    time: u64,
    content: Content,
}
#[derive(Default)]
struct Items(Vec<Item>);
impl Items {
    fn add(&mut self, id: u64, hash: u64, content: Content) {
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as u64);
        let item = match self.0.iter().position(|i| i.hash == hash) {
            Some(at) => Item {
                time,
                ..self.0.remove(at)
            },
            None => Item {
                id,
                hash,
                time,
                content,
            },
        };
        self.0.insert(0, item);
        self.0.truncate(MOST);
    }
}
pub struct Picture {
    width: usize,
    height: usize,
    rgba: Vec<u8>,
}
#[derive(Default)]
pub struct Shared {
    items: Mutex<Items>,
    next: AtomicU64,
    /// The shelf stays open when another window is clicked.
    pinned: AtomicBool,
    /// The screen being cut, and whether its text is wanted.
    screen: Mutex<Option<(Arc<Picture>, String)>>,
    busy: AtomicBool,
}
pub type State = Arc<Shared>;

fn hash(of: impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    of.hash(&mut h);
    h.finish()
}
fn encode(p: &Picture) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, p.width as u32, p.height as u32);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    e.set_compression(png::Compression::Fast);
    let mut w = e.write_header().map_err(err)?;
    w.write_image_data(&p.rgba).map_err(err)?;
    w.finish().map_err(err)?;
    Ok(out)
}
fn add(app: &AppHandle, hash: u64, content: Content) {
    let shared = app.state::<State>();
    if let Ok(mut items) = shared.items.lock() {
        items.add(shared.next.fetch_add(1, Relaxed) + 1, hash, content);
    }
    let _ = app.emit_to("shelf", "shelf-changed", ());
    native::notice(app);
}
/// What the notice shows: a line about every item, then the pictures it has not been given yet.
pub fn parcel(app: &AppHandle, sent: &mut HashSet<u64>) -> Vec<u8> {
    let shared = app.state::<State>();
    let Ok(items) = shared.items.lock() else {
        return b"{\"items\":[]}\n".into();
    };
    let mut pictures = vec![];
    let list: Vec<_> = items
        .0
        .iter()
        .map(|i| match &i.content {
            Content::Text(text) => {
                json!({"id": i.id, "text": text.chars().take(200).collect::<String>()})
            }
            Content::Picture(_, bytes) => {
                let fresh = sent.insert(i.id);
                if fresh {
                    pictures.extend_from_slice(bytes);
                }
                json!({"id": i.id, "text": null, "bytes": if fresh { bytes.len() } else { 0 }})
            }
        })
        .collect();
    let mut out = json!({"items": list}).to_string().into_bytes();
    out.push(b'\n');
    out.append(&mut pictures);
    out
}
/// What was chosen on the notice.
pub fn obey(app: &AppHandle, line: &str) {
    let shared = app.state::<State>();
    let (order, id) = line.split_once(' ').unwrap_or((line, ""));
    let id = id.parse::<u64>().unwrap_or_default();
    match order {
        "copy" => {
            let text = shared.items.lock().ok().and_then(|items| {
                let item = items.0.iter().find(|i| i.id == id)?;
                match &item.content {
                    Content::Text(text) => Some(text.clone()),
                    Content::Picture(..) => None,
                }
            });
            if let Some(text) = text
                && let Err(e) = arboard::Clipboard::new().and_then(|mut c| c.set_text(text))
            {
                eprintln!("copy: {e}");
            }
        }
        "remove" | "clear" => {
            if let Ok(mut items) = shared.items.lock() {
                items.0.retain(|i| order == "remove" && i.id != id);
            }
            let _ = app.emit_to("shelf", "shelf-changed", ());
        }
        "open" => {
            let app = app.clone();
            let _ = app.clone().run_on_main_thread(move || {
                let _ = open(&app);
            });
        }
        "off" => {
            app.state::<settings::Store>()
                .set(|s| s.shelf_notice = false);
            if let Some(item) = app.try_state::<super::NoticeItem>() {
                let _ = item.0.set_checked(false);
            }
        }
        _ => {}
    }
}
fn add_picture(app: &AppHandle, p: &Picture) -> Result<()> {
    let hash = hash((p.width, p.height, &p.rgba));
    add(
        app,
        hash,
        Content::Picture("image/png", Arc::new(encode(p)?)),
    );
    Ok(())
}
fn picture_type(path: &std::path::Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        _ => return None,
    })
}

/// On X11 the program that copies hands the contents out itself. Without one lasting owner everything
/// this app copies is gone at once, unless the desktop has a clipboard manager.
#[cfg(target_os = "linux")]
static OWNER: Mutex<Option<arboard::Clipboard>> = Mutex::new(None);
/// Offers the last copy to the clipboard manager before the program ends.
#[cfg(target_os = "linux")]
pub fn stop() {
    if let Ok(mut owner) = OWNER.lock() {
        *owner = None;
    }
}

/// Follows the clipboard while the shelf is switched on.
pub fn start(app: &AppHandle) {
    #[cfg(target_os = "linux")]
    if let Ok(mut owner) = OWNER.lock() {
        *owner = arboard::Clipboard::new().ok();
    }
    app.manage(State::default());
    let app = app.clone();
    std::thread::spawn(move || {
        let Some(mut watch) = system::Watch::new() else {
            return;
        };
        let mut seen = None;
        loop {
            std::thread::sleep(Duration::from_millis(400));
            if !app.state::<settings::Store>().get().shelf {
                seen = None;
                continue;
            }
            let now = watch.count();
            // What was copied before it was switched on stays out.
            if seen.replace(now).is_none_or(|before| before == now) {
                continue;
            }
            for _ in 0..4 {
                // The program that copies may still hold the clipboard.
                std::thread::sleep(Duration::from_millis(60));
                if watch.secret() || take(&app) {
                    break;
                }
            }
        }
    });
}
fn take(app: &AppHandle) -> bool {
    let Ok(mut c) = arboard::Clipboard::new() else {
        return false;
    };
    // One picture copied in the file manager; other files are no use here.
    if let Ok(files) = c.get().file_list()
        && !files.is_empty()
    {
        if let [file] = &files[..]
            && let Some(kind) = picture_type(file)
            && file
                .metadata()
                .is_ok_and(|m| m.len() <= LARGEST_PICTURE as u64)
            && let Ok(bytes) = std::fs::read(file)
        {
            add(app, hash(&bytes), Content::Picture(kind, Arc::new(bytes)));
        }
        return true;
    }
    if let Ok(text) = c.get_text()
        && !text.trim().is_empty()
    {
        if text.len() <= LONGEST_TEXT {
            add(app, hash(&text), Content::Text(text));
        }
        return true;
    }
    if let Ok(image) = c.get_image() {
        if image.width * image.height <= LARGEST_PICTURE {
            let p = Picture {
                width: image.width,
                height: image.height,
                rgba: image.bytes.into_owned(),
            };
            let _ = add_picture(app, &p);
        }
        return true;
    }
    false
}

pub fn open(app: &AppHandle) -> tauri::Result<()> {
    let w = super::window(app, "shelf")?;
    if w.is_visible()? && w.is_focused()? {
        return w.hide();
    }
    if !w.is_visible()? {
        island::place(app, &w, SIZE, island::Spot::Pointer)?;
    }
    w.show()?;
    w.set_focus()
}
/// Clicking elsewhere closes the shelf, unless it is pinned.
pub fn left(app: &AppHandle) {
    if !app.state::<State>().pinned.load(Relaxed)
        && let Some(w) = app.get_webview_window("shelf")
    {
        let _ = w.hide();
    }
}
/// Takes a picture of the screen the pointer is on and lets the user cut a part of it.
pub fn snip(app: &AppHandle, mode: &str) {
    // The native window draws on the picture as well. Reading text is still the page's work, and Linux
    // and the smoke test keep the page for everything.
    if mode.is_empty() && !cfg!(any(target_os = "linux", feature = "smoke-test")) {
        if let Some(shelf) = app.get_webview_window("shelf")
            && shelf.is_visible().unwrap_or(false)
        {
            let _ = shelf.hide();
            std::thread::sleep(Duration::from_millis(250));
        }
        match native::open(app, "snip") {
            Ok(()) => return,
            Err(e) => eprintln!("snip: {e}"),
        }
    }
    let (app, mode) = (app.clone(), mode.to_owned());
    std::thread::spawn(move || {
        let shared = app.state::<State>().inner().clone();
        let cutting = app
            .get_webview_window("snip")
            .is_some_and(|w| w.is_visible().unwrap_or(false));
        if cutting || shared.busy.swap(true, Relaxed) {
            return;
        }
        if let Err(e) = snip_now(&app, &shared, mode) {
            eprintln!("snip: {e}");
            use tauri_plugin_notification::NotificationExt;
            let text = if super::turkish() {
                "Ekran görüntüsü alınamadı."
            } else {
                "The screen could not be captured."
            };
            let _ = app
                .notification()
                .builder()
                .title("Reminote")
                .body(text)
                .show();
        }
        shared.busy.store(false, Relaxed);
    });
}
fn snip_now(app: &AppHandle, shared: &Shared, mode: String) -> Result<()> {
    if let Some(shelf) = app.get_webview_window("shelf")
        && shelf.is_visible().map_err(err)?
    {
        shelf.hide().map_err(err)?;
        std::thread::sleep(Duration::from_millis(250));
    }
    let c = app.cursor_position().map_err(err)?;
    let monitor = app
        .monitor_from_point(c.x, c.y)
        .map_err(err)?
        .or(app.primary_monitor().map_err(err)?)
        .ok_or("No screen")?;
    let mut picture = capture(&monitor)?;
    for pixel in picture.rgba.as_chunks_mut::<4>().0 {
        pixel[3] = 255;
    }
    *shared.screen.lock().map_err(err)? = Some((Arc::new(picture), mode));
    let w = super::window(app, "snip").map_err(err)?;
    #[cfg(target_os = "macos")]
    let _ = w.set_simple_fullscreen(false);
    w.set_position(*monitor.position()).map_err(err)?;
    w.set_size(*monitor.size()).map_err(err)?;
    w.set_position(*monitor.position()).map_err(err)?;
    // The page draws the picture first and then asks to be shown.
    w.emit_to("snip", "snip-start", ()).map_err(err)
}
#[cfg(any(target_os = "macos", windows))]
fn capture(monitor: &tauri::Monitor) -> Result<Picture> {
    // macOS counts in points.
    let scale = if cfg!(target_os = "macos") {
        monitor.scale_factor()
    } else {
        1.
    };
    let middle =
        |start: i32, length: u32| ((start as f64 + length as f64 / 2.) / scale).round() as i32;
    let (at, size) = (monitor.position(), monitor.size());
    let image = xcap::Monitor::from_point(middle(at.x, size.width), middle(at.y, size.height))
        .and_then(|m| m.capture_image())
        .map_err(err)?;
    Ok(Picture {
        width: image.width() as usize,
        height: image.height() as usize,
        rgba: image.into_raw(),
    })
}
#[cfg(target_os = "linux")]
fn capture(monitor: &tauri::Monitor) -> Result<Picture> {
    use x11rb::{connection::Connection, protocol::xproto::*};
    // Under Wayland only the desktop's own tool may take pictures.
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        return Err("Wayland".into());
    }
    let (x, screen) = x11rb::connect(None).map_err(err)?;
    let root = x.setup().roots[screen].root;
    let (at, size) = (monitor.position(), monitor.size());
    let image = x
        .get_image(
            ImageFormat::Z_PIXMAP,
            root,
            at.x as i16,
            at.y as i16,
            size.width as u16,
            size.height as u16,
            !0,
        )
        .map_err(err)?
        .reply()
        .map_err(err)?;
    let (width, height) = (size.width as usize, size.height as usize);
    let mut rgba = image.data;
    if rgba.len() != width * height * 4 {
        return Err("Unknown screen format".into());
    }
    for pixel in rgba.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Ok(Picture {
        width,
        height,
        rgba,
    })
}

fn only(w: &WebviewWindow, labels: &[&str]) -> Result<()> {
    if labels.contains(&w.label()) {
        Ok(())
    } else {
        Err("Shelf only".into())
    }
}
/// What the pages of the shelf and the snip ask for.
#[tauri::command]
pub async fn shelf(window: WebviewWindow, op: String, arg: Value) -> Result<Value> {
    only(&window, &["shelf", "snip"])?;
    let app = window.app_handle();
    let shared = app.state::<State>();
    let store = app.state::<settings::Store>();
    let id = arg.as_u64().unwrap_or_default();
    match op.as_str() {
        "list" => {
            let items = shared.items.lock().map_err(err)?;
            let items: Vec<_> = items
                .0
                .iter()
                .map(|i| match &i.content {
                    Content::Text(text) => json!({"id": i.id, "time": i.time, "text": text}),
                    Content::Picture(kind, _) => json!({"id": i.id, "time": i.time, "type": kind}),
                })
                .collect();
            return Ok(json!({"on": store.get().shelf, "items": items}));
        }
        "on" => store.set(|s| s.shelf = arg == true),
        "pin" => shared.pinned.store(arg == true, Relaxed),
        "remove" => shared.items.lock().map_err(err)?.0.retain(|i| i.id != id),
        "clear" => shared.items.lock().map_err(err)?.0.clear(),
        "text" => arboard::Clipboard::new()
            .and_then(|mut c| c.set_text(arg.as_str().unwrap_or_default()))
            .map_err(err)?,
        "snip" => snip(app, arg.as_str().unwrap_or_default()),
        "mode" => {
            let screen = shared.screen.lock().map_err(err)?;
            return Ok(json!(screen.as_ref().map(|s| &s.1)));
        }
        "ready" if window.label() == "snip" => {
            window.show().map_err(err)?;
            #[cfg(target_os = "macos")]
            window.set_simple_fullscreen(true).map_err(err)?;
            window.set_focus().map_err(err)?;
        }
        "close" => {
            #[cfg(target_os = "macos")]
            if window.label() == "snip" {
                let _ = window.set_simple_fullscreen(false);
            }
            window.hide().map_err(err)?;
            if window.label() == "snip" {
                *shared.screen.lock().map_err(err)? = None;
            }
        }
        _ => return Err("Unknown action".into()),
    }
    Ok(Value::Null)
}
/// A picture on the shelf, as it is stored.
#[tauri::command]
pub async fn shelf_picture(window: WebviewWindow, id: u64) -> Result<ipc::Response> {
    only(&window, &["shelf"])?;
    let shared = window.state::<State>();
    let items = shared.items.lock().map_err(err)?;
    let found = items.0.iter().find(|i| i.id == id).map(|i| &i.content);
    let Some(Content::Picture(_, bytes)) = found else {
        return Err("Gone".into());
    };
    Ok(ipc::Response::new(bytes.to_vec()))
}
/// The screen to cut: width and height as 32-bit numbers, then the pixels.
#[tauri::command]
pub async fn snip_screen(window: WebviewWindow) -> Result<ipc::Response> {
    only(&window, &["snip"])?;
    let shared = window.state::<State>();
    let picture = shared
        .screen
        .lock()
        .map_err(err)?
        .as_ref()
        .map(|s| s.0.clone())
        .ok_or("Gone")?;
    let mut out = Vec::with_capacity(8 + picture.rgba.len());
    out.extend((picture.width as u32).to_le_bytes());
    out.extend((picture.height as u32).to_le_bytes());
    out.extend(&picture.rgba);
    Ok(ipc::Response::new(out))
}
/// Puts a picture on the clipboard: pixels as the body, `width` and `height` as headers, and the
/// number of the shelf's item in `id`. A new one goes on the shelf too, even while it is switched off.
#[tauri::command]
pub async fn shelf_copy(window: WebviewWindow, request: ipc::Request<'_>) -> Result<()> {
    only(&window, &["shelf", "snip"])?;
    let app = window.app_handle().clone();
    let (width, height, rgba) = island::pixels(&request)?;
    let id = request.headers().get("id").and_then(|v| v.to_str().ok());
    let id = id.and_then(|s| s.parse::<u64>().ok());
    async_runtime::spawn_blocking(move || {
        let p = Picture {
            width,
            height,
            rgba,
        };
        match id {
            // It comes back from the clipboard in this form.
            Some(id) => {
                let shared = app.state::<State>();
                let mut items = shared.items.lock().map_err(err)?;
                if let Some(item) = items.0.iter_mut().find(|i| i.id == id) {
                    item.hash = hash((p.width, p.height, &p.rgba));
                }
            }
            None => add_picture(&app, &p)?,
        }
        island::copy_picture(p.width, p.height, p.rgba)
    })
    .await
    .map_err(err)?
}
/// Saves a picture among the user's pictures, never over another file, and returns its path.
#[tauri::command]
pub async fn shelf_save(window: WebviewWindow, request: ipc::Request<'_>) -> Result<String> {
    only(&window, &["shelf", "snip"])?;
    let name = request.headers().get("name").and_then(|v| v.to_str().ok());
    let name = percent_encoding::percent_decode_str(name.ok_or("Missing name")?)
        .decode_utf8()
        .map_err(err)?;
    let name = super::files::checked_name(&name)?.to_owned();
    let ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("Missing contents".into());
    };
    let paths = window.path();
    let dir: PathBuf = paths
        .picture_dir()
        .or_else(|_| paths.download_dir())
        .map_err(err)?;
    std::fs::create_dir_all(&dir).map_err(err)?;
    let path = island::write_new(&super::free_name(dir.join(name)), bytes).map_err(err)?;
    let _ = tauri_plugin_opener::reveal_item_in_dir(&path);
    Ok(path.to_string_lossy().into_owned())
}

#[cfg(windows)]
mod system {
    use windows_sys::{Win32::System::DataExchange::*, w};
    pub struct Watch([u32; 3]);
    impl Watch {
        pub fn new() -> Option<Self> {
            let id = |name| unsafe { RegisterClipboardFormatW(name) };
            Some(Self([
                id(w!("ExcludeClipboardContentFromMonitorProcessing")),
                id(w!("CanIncludeInClipboardHistory")),
                id(w!("Clipboard Viewer Ignore")),
            ]))
        }
        /// Goes up with every copy.
        pub fn count(&mut self) -> u64 {
            unsafe { GetClipboardSequenceNumber() as u64 }
        }
        /// Password managers mark what no history may keep.
        pub fn secret(&self) -> bool {
            self.0
                .iter()
                .any(|f| unsafe { IsClipboardFormatAvailable(*f) } != 0)
        }
    }
}
#[cfg(target_os = "macos")]
mod system {
    use objc2_app_kit::NSPasteboard;
    pub struct Watch;
    impl Watch {
        pub fn new() -> Option<Self> {
            Some(Self)
        }
        pub fn count(&mut self) -> u64 {
            NSPasteboard::generalPasteboard().changeCount() as u64
        }
        /// The marks of nspasteboard.org, which password managers use.
        pub fn secret(&self) -> bool {
            NSPasteboard::generalPasteboard().types().is_some_and(|t| {
                t.iter().any(|t| {
                    let t = t.to_string();
                    t == "org.nspasteboard.ConcealedType" || t == "org.nspasteboard.TransientType"
                })
            })
        }
    }
}
#[cfg(target_os = "linux")]
mod system {
    use x11rb::{
        connection::Connection,
        protocol::{Event, xfixes::*, xproto::ConnectionExt as _},
        rust_connection::RustConnection,
    };
    pub struct Watch(RustConnection, u64);
    impl Watch {
        pub fn new() -> Option<Self> {
            let (x, screen) = x11rb::connect(None).ok()?;
            let root = x.setup().roots[screen].root;
            let clipboard = x.intern_atom(false, b"CLIPBOARD").ok()?.reply().ok()?.atom;
            x.xfixes_query_version(5, 0).ok()?.reply().ok()?;
            x.xfixes_select_selection_input(
                root,
                clipboard,
                SelectionEventMask::SET_SELECTION_OWNER,
            )
            .ok()?
            .check()
            .ok()?;
            Some(Self(x, 0))
        }
        pub fn count(&mut self) -> u64 {
            while let Ok(Some(event)) = self.0.poll_for_event() {
                if matches!(event, Event::XfixesSelectionNotify(_)) {
                    self.1 += 1;
                }
            }
            self.1
        }
        /// X11 has no common mark for this.
        pub fn secret(&self) -> bool {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn text(items: &Items) -> Vec<&str> {
        items
            .0
            .iter()
            .map(|i| match &i.content {
                Content::Text(s) => s.as_str(),
                Content::Picture(kind, _) => kind,
            })
            .collect()
    }
    #[test]
    fn keeps_ten_and_moves_repeats_up() {
        let mut items = Items::default();
        for n in 0..12 {
            items.add(n, hash(n), Content::Text(n.to_string()));
        }
        assert_eq!(items.0.len(), MOST);
        assert_eq!(text(&items)[0], "11");
        items.add(99, hash(5u64), Content::Text("5".into()));
        assert_eq!((text(&items)[0], items.0[0].id), ("5", 5));
        assert_eq!(items.0.len(), MOST);
    }
    #[test]
    fn pictures_become_png() {
        let p = Picture {
            width: 2,
            height: 1,
            rgba: vec![255, 0, 0, 255, 0, 0, 255, 255],
        };
        let bytes = encode(&p).unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
            .read_info()
            .unwrap();
        let mut out = vec![0; 8];
        reader.next_frame(&mut out).unwrap();
        assert_eq!(out, p.rgba);
    }
    #[test]
    fn knows_picture_files() {
        assert_eq!(picture_type("a/B.JPG".as_ref()), Some("image/jpeg"));
        assert_eq!(picture_type("a.docx".as_ref()), None);
    }
}
