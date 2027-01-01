//! The file island: while a file is dragged anywhere on the desktop, holding a wheel shortcut opens
//! the wheel over the pointer in a small window of its own, which takes the drop.
use super::{Result, err, media, settings};
use serde_json::{Value, json};
use std::{
    io::Write,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU8, Ordering::Relaxed},
    },
    time::Duration,
};
use tauri::{
    AppHandle, DragDropEvent, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewWindow,
    async_runtime,
};

const WHEEL: (f64, f64) = (460., 460.);
const TOOLS: (f64, f64) = (980., 700.);
const CARD: (f64, f64) = (560., 128.);
const SHIFT: u8 = 1;
const ALT: u8 = 2;
const COMMAND: u8 = 4;
const TAB: u8 = 8;
/// Held with Tab this key changes the program in front, also in the middle of a drag.
const SWITCHER: u8 = if cfg!(target_os = "macos") {
    COMMAND
} else {
    ALT
};
/// Ticks that key is held before it opens the wheel, for Tab to follow.
const PATIENCE: u32 = 8;
/// A look at the pointer every 30 ms while a button is down.
const TICK: Duration = Duration::from_millis(30);
const IDLE: Duration = Duration::from_millis(90);

#[derive(Default)]
pub struct Shared {
    /// Files were dropped, and their tools are on screen.
    open: AtomicBool,
    /// Files came in, so this is a drag the island can take.
    confirmed: AtomicBool,
    /// Key of the wheel on screen, 0 without one.
    keys: AtomicU8,
    /// Over the wheel now, dropped on it, and made from what was dropped.
    coming: Mutex<Vec<PathBuf>>,
    files: Mutex<Vec<PathBuf>>,
    saved: Mutex<Vec<PathBuf>>,
    /// FFmpeg at work for the page.
    work: media::Work,
}
pub type State = Arc<Shared>;

#[derive(Clone, Copy, Default)]
struct Input {
    down: bool,
    drag: bool,
    keys: u8,
    /// The pointer is on the island, or close to it.
    near: bool,
    confirmed: bool,
}
#[derive(Debug, PartialEq)]
enum Step {
    Stay,
    Show(u8),
    Keys(u8),
    Hide,
}
#[derive(Default)]
struct Machine {
    shown: bool,
    /// The wheel on screen.
    key: u8,
    /// Every key held at the last look, and the one of them that counts.
    held: u8,
    latest: u8,
    /// Left with this key held: it has to change before the wheel comes back.
    left: u8,
    ticks: u32,
    /// Something has been dragged since the button went down.
    dragging: bool,
    /// Ticks the switcher key has been the one that counts.
    waited: u32,
    /// Changing programs, until that key is let go.
    away: bool,
}
impl Machine {
    fn hide(&mut self) -> Step {
        self.shown = false;
        self.ticks = 0;
        Step::Hide
    }
    /// The key pressed last wins; when it is let go, one still held takes over.
    fn pick(&mut self, held: u8) -> u8 {
        let new = held & !self.held;
        self.held = held;
        let from = if new != 0 {
            new
        } else if held & self.latest != 0 {
            self.latest
        } else {
            held
        };
        // The lowest one, when several came at once.
        self.latest = from.isolate_lowest_one();
        self.latest
    }
    /// Whether the next step needs the window and where the pointer is on it. With the wheel up a drag
    /// that no longer shows is still one, see `step`.
    fn watches(&self, down: bool, drag: bool) -> bool {
        down && (drag || self.shown)
    }
    fn step(&mut self, i: Input) -> Step {
        self.away = i.keys & SWITCHER != 0 && (self.away || i.keys & TAB != 0);
        let key = self.pick(if self.away { 0 } else { i.keys & !TAB });
        self.waited = if key == SWITCHER { self.waited + 1 } else { 0 };
        // A drag lasts until the button is let go. What shows it can go away before: Windows hides the
        // picture under the pointer over any window that does not draw it, ours too.
        self.dragging = i.down && (self.dragging || i.drag);
        if !i.down {
            self.left = 0;
        }
        if !self.dragging {
            // The drop reaches the page a moment after the button is let go.
            self.ticks += 1;
            return if self.shown && self.ticks > 12 {
                self.hide()
            } else {
                Step::Stay
            };
        }
        if !self.shown {
            if key != self.left {
                self.left = 0;
            }
            if key == 0 || key == self.left || (1..=PATIENCE).contains(&self.waited) {
                return Step::Stay;
            }
            (self.shown, self.key, self.ticks) = (true, key, 0);
            return Step::Show(key);
        }
        // Without files after 1.5 s this is no drag, or its program keeps the drop to itself.
        self.ticks = if i.confirmed { 0 } else { self.ticks + 1 };
        if self.away || !i.near || self.ticks > 50 {
            self.left = key;
            return self.hide();
        }
        // Open, it no longer needs the key: another one changes the wheel.
        if key != 0 && key != self.key {
            self.key = key;
            return Step::Keys(key);
        }
        Step::Stay
    }
}

pub fn start(app: &AppHandle) {
    app.manage(State::default());
    let app = app.clone();
    std::thread::spawn(move || {
        let Some(mut system) = system::System::new(&app) else {
            return;
        };
        let shared = app.state::<State>().inner().clone();
        let mut machine = Machine::default();
        loop {
            let (down, drag, keys) = system.read();
            std::thread::sleep(if down || machine.shown { TICK } else { IDLE });
            if shared.open.load(Relaxed) || !app.state::<settings::Store>().get().island {
                if machine.shown && !shared.open.load(Relaxed) {
                    hide(&app, &shared);
                }
                machine = Machine::default();
                continue;
            }
            let mut input = Input {
                down,
                drag,
                keys,
                confirmed: shared.confirmed.load(Relaxed),
                near: false,
            };
            if machine.watches(down, drag) {
                // Made with the first drag, so that it is ready when the keys come.
                let Ok(island) = super::window(&app, "island") else {
                    continue;
                };
                input.near = machine.shown && near(&island).unwrap_or(true);
            }
            let step = machine.step(input);
            #[cfg(debug_assertions)]
            if step != Step::Stay {
                eprintln!("island {step:?} files={}", input.confirmed);
            }
            match step {
                // The web view may still be taking its drop targets away when a wheel opens early.
                #[cfg(windows)]
                Step::Stay if machine.shown && !input.confirmed && machine.ticks % 5 == 1 => {
                    if let Some(w) = app.get_webview_window("island")
                        && super::drop_target::arm(&w)
                    {
                        system.nudge();
                    }
                }
                Step::Stay => {}
                Step::Show(keys) => {
                    shared.confirmed.store(false, Relaxed);
                    shared.keys.store(keys, Relaxed);
                    if let Err(e) = show(&app, keys) {
                        eprintln!("island: {e}");
                    }
                    system.nudge();
                }
                Step::Keys(keys) => {
                    shared.keys.store(keys, Relaxed);
                    let _ = app.emit_to("island", "island-keys", keys);
                }
                Step::Hide => hide(&app, &shared),
            }
        }
    });
}
fn near(w: &WebviewWindow) -> tauri::Result<bool> {
    let (c, at, size) = (w.cursor_position()?, w.outer_position()?, w.outer_size()?);
    // Room to come back in after sliding over the edge.
    let gap = 90. * w.scale_factor()?;
    let inside =
        |c: f64, at: i32, size: u32| c >= at as f64 - gap && c <= at as f64 + size as f64 + gap;
    Ok(inside(c.x, at.x, size.width) && inside(c.y, at.y, size.height))
}
/// Where on the pointer's screen.
#[derive(PartialEq)]
pub enum Spot {
    Pointer,
    Middle,
    Bottom,
}
pub fn place(
    app: &AppHandle,
    w: &WebviewWindow,
    size: (f64, f64),
    spot: Spot,
) -> tauri::Result<()> {
    let c = app.cursor_position()?;
    let Some(m) = app.monitor_from_point(c.x, c.y)?.or(app.primary_monitor()?) else {
        return Ok(());
    };
    let area = m.work_area();
    let fit = |wanted: f64, most: u32| (wanted * m.scale_factor()).min(most as f64);
    let (width, height) = (fit(size.0, area.size.width), fit(size.1, area.size.height));
    let start = |c: f64, at: i32, most: u32, own: f64| {
        let (at, free) = (at as f64, most as f64 - own);
        if spot == Spot::Pointer {
            (c - own / 2.).clamp(at, at + free)
        } else {
            at + free / 2.
        }
    };
    let x = start(c.x, area.position.x, area.size.width, width);
    let y = match spot {
        Spot::Bottom => {
            area.position.y as f64 + area.size.height as f64 - height - 20. * m.scale_factor()
        }
        _ => start(c.y, area.position.y, area.size.height, height),
    };
    let at = PhysicalPosition::new(x, y);
    // A screen with another scale resizes the window as it arrives.
    w.set_position(at)?;
    w.set_size(PhysicalSize::new(width, height))?;
    w.set_position(at)
}
fn show(app: &AppHandle, keys: u8) -> tauri::Result<()> {
    let w = super::window(app, "island")?;
    place(app, &w, WHEEL, Spot::Pointer)?;
    #[cfg(windows)]
    super::drop_target::arm(&w);
    w.emit_to("island", "island-keys", keys)?;
    w.show()
}
fn hide(app: &AppHandle, shared: &Shared) {
    shared.keys.store(0, Relaxed);
    let _ = app.emit_to("island", "island-keys", 0);
    if let Some(w) = app.get_webview_window("island") {
        let _ = w.hide();
    }
}
/// A drag over the island itself, as the system reports it.
pub fn dragged(app: &AppHandle, event: &DragDropEvent) {
    #[cfg(debug_assertions)]
    if !matches!(event, DragDropEvent::Over { .. }) {
        eprintln!("island drag {event:?}");
    }
    let Some(w) = app.get_webview_window("island") else {
        return;
    };
    let shared = app.state::<State>();
    let at = |p: &PhysicalPosition<f64>| {
        let p = p.to_logical::<f64>(w.scale_factor().unwrap_or(1.));
        (p.x, p.y)
    };
    let payload = match event {
        DragDropEvent::Enter { paths, position } if !paths.is_empty() => {
            shared.confirmed.store(true, Relaxed);
            let files = describe(paths);
            if let Ok(mut list) = shared.coming.lock() {
                *list = paths.clone();
            }
            json!({"files": files, "at": at(position)})
        }
        DragDropEvent::Over { position } => json!({"at": at(position)}),
        DragDropEvent::Drop { paths, position } if !paths.is_empty() => {
            if let Ok(mut list) = shared.coming.lock() {
                *list = paths.clone();
            }
            json!({"files": describe(paths), "at": at(position), "drop": true})
        }
        DragDropEvent::Leave => json!({"leave": true}),
        _ => return,
    };
    let _ = app.emit_to("island", "island-drag", payload);
}
fn describe(paths: &[PathBuf]) -> Vec<Value> {
    paths
        .iter()
        .map(|p| {
            let m = p.metadata().ok();
            json!({
                "name": p.file_name().unwrap_or(p.as_os_str()).to_string_lossy(),
                "dir": m.as_ref().is_some_and(|m| m.is_dir()),
                "size": m.map_or(0, |m| m.len()),
            })
        })
        .collect()
}
/// The file dropped on the island as number `n`; the page never names a path itself.
fn given(app: &AppHandle, n: usize) -> Result<PathBuf> {
    let shared = app.state::<State>();
    let list = shared.files.lock().map_err(err)?;
    list.get(n).cloned().ok_or_else(|| "Unknown file".into())
}
fn only_island(w: &WebviewWindow) -> Result<()> {
    if w.label() == "island" {
        Ok(())
    } else {
        Err("Island only".into())
    }
}
const MOST: u64 = 1024 * 1024 * 1024;
#[tauri::command]
pub async fn island_read(window: WebviewWindow, n: usize) -> Result<tauri::ipc::Response> {
    only_island(&window)?;
    let path = given(window.app_handle(), n)?;
    async_runtime::spawn_blocking(move || {
        let m = path.metadata().map_err(err)?;
        if !m.is_file() || m.len() > MOST {
            return Err("Too large".into());
        }
        std::fs::read(&path)
            .map(tauri::ipc::Response::new)
            .map_err(err)
    })
    .await
    .map_err(err)?
}
/// Writes a result next to file `n`, or to Downloads when that folder takes no files. Nothing is
/// ever replaced. The name and the number come as headers, the contents as the body.
#[tauri::command]
pub async fn island_save(
    window: WebviewWindow,
    request: tauri::ipc::Request<'_>,
) -> Result<String> {
    only_island(&window)?;
    let app = window.app_handle().clone();
    let head = |key: &str| request.headers().get(key).and_then(|v| v.to_str().ok());
    let name = head("name").ok_or("Missing name")?;
    let name = percent_encoding::percent_decode_str(name)
        .decode_utf8()
        .map_err(err)?;
    let name = super::files::checked_name(&name)?.to_owned();
    let n = head("file").and_then(|s| s.parse().ok()).unwrap_or(0);
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("Missing contents".into());
    };
    let bytes = bytes.clone();
    async_runtime::spawn_blocking(move || {
        let near = given(&app, n)?.parent().map(PathBuf::from);
        let dirs = near.into_iter().chain(app.path().download_dir().ok());
        let mut last = "No folder".to_string();
        for dir in dirs {
            match write_new(&super::free_name(dir.join(&name)), &bytes) {
                Ok(path) => {
                    let shared = app.state::<State>();
                    shared.saved.lock().map_err(err)?.push(path.clone());
                    return Ok(path.to_string_lossy().into_owned());
                }
                Err(e) => last = e.to_string(),
            }
        }
        Err(last)
    })
    .await
    .map_err(err)?
}
/// FFmpeg for the page: whether it is there, or how many megabytes it would take to fetch.
pub(crate) fn tools_dir(app: &AppHandle) -> Result<PathBuf> {
    Ok(app
        .path()
        .app_local_data_dir()
        .map_err(err)?
        .join("ffmpeg-9.0"))
}
fn tell_progress(app: &AppHandle) -> impl Fn(f64) + use<> {
    let (app, last) = (app.clone(), Mutex::new(std::time::Instant::now()));
    move |n| {
        // Enough for a bar to move smoothly.
        if let Ok(mut t) = last.lock()
            && (n >= 1. || t.elapsed() > Duration::from_millis(120))
        {
            *t = std::time::Instant::now();
            let _ = app.emit_to("island", "island-progress", n);
        }
    }
}
#[tauri::command]
pub async fn island_setup(window: WebviewWindow, install: bool) -> Result<Value> {
    only_island(&window)?;
    let app = window.app_handle();
    let dir = tools_dir(app)?;
    if install {
        let shared = app.state::<State>().inner().clone();
        media::install(&dir, &shared.work, tell_progress(app)).await?;
    }
    Ok(json!({"ready": media::Tools::find(&dir).is_some(), "megabytes": media::download_size()}))
}
/// Runs `run` with FFmpeg, away from the threads the windows need.
async fn with_engine<T: Send + 'static>(
    app: &AppHandle,
    run: impl FnOnce(&media::Engine, &AppHandle) -> Result<T> + Send + 'static,
) -> Result<T> {
    let tools = media::Tools::find(&tools_dir(app)?).ok_or("setup")?;
    let (app, shared) = (app.clone(), app.state::<State>().inner().clone());
    async_runtime::spawn_blocking(move || {
        let progress = tell_progress(&app);
        let engine = media::Engine {
            tools,
            work: &shared.work,
            progress: &progress,
        };
        run(&engine, &app)
    })
    .await
    .map_err(err)?
}
/// A file to write to, next to the original or else in Downloads. It is gone when nothing keeps it.
fn beside(app: &AppHandle, from: &Path, ext: &str) -> Result<tempfile::NamedTempFile> {
    let near = from.parent().map(PathBuf::from);
    let mut last = "No folder".to_owned();
    for dir in near.into_iter().chain(app.path().download_dir().ok()) {
        match tempfile::Builder::new()
            .prefix(".reminote-")
            .suffix(&format!(".{ext}"))
            .tempfile_in(dir)
        {
            Ok(f) => return Ok(f),
            Err(e) => last = e.to_string(),
        }
    }
    Err(last)
}
/// Gives a finished file its name; nothing is ever replaced.
fn keep(app: &AppHandle, file: tempfile::TempPath, name: &str) -> Result<String> {
    let name = super::files::checked_name(name)?;
    let mut file = file;
    for _ in 0..5 {
        let to = super::free_name(file.with_file_name(name));
        match file.persist_noclobber(&to) {
            Ok(()) => {
                let shared = app.state::<State>();
                shared.saved.lock().map_err(err)?.push(to.clone());
                return Ok(to.to_string_lossy().into_owned());
            }
            // Taken a moment ago: the next free name.
            Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => file = e.path,
            Err(e) => return Err(e.error.to_string()),
        }
    }
    Err("No free name".into())
}
/// Works on dropped file `n`, or on all of them to join; `suffix` goes into the new names.
#[tauri::command]
pub async fn island_media(
    window: WebviewWindow,
    n: usize,
    job: media::Job,
    suffix: String,
) -> Result<Vec<String>> {
    only_island(&window)?;
    let app = window.app_handle();
    let from = given(app, n)?;
    let all = app.state::<State>().files.lock().map_err(err)?.clone();
    with_engine(app, move |engine, app| {
        let stem = from.file_stem().unwrap_or_default().to_string_lossy();
        let old = from
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        let film = engine.info(&from)?.video.is_some();
        let own = media::own_format(&old);
        let ext = match job.op.as_str() {
            "convert" => job.to.as_str(),
            // These choose their own streams.
            "compress" | "fit" => {
                if film {
                    "mp4"
                } else {
                    "m4a"
                }
            }
            "join" if film => "mp4",
            _ => own,
        };
        let add = |k: &str| {
            if suffix.is_empty() {
                format!("{stem}{k}.{ext}")
            } else {
                format!("{stem}-{suffix}{k}.{ext}")
            }
        };
        if job.op == "split" {
            let parts = job.parts.unwrap_or(2);
            let files = (0..parts.min(100))
                .map(|_| Ok(beside(app, &from, ext)?.into_temp_path()))
                .collect::<Result<Vec<_>>>()?;
            engine.split(&from, parts, &|k| files[k as usize - 1].to_path_buf())?;
            return files
                .into_iter()
                .enumerate()
                .map(|(k, f)| keep(app, f, &add(&format!("-{}", k + 1))))
                .collect();
        }
        // Closed first: FFmpeg opens it itself.
        let out = beside(app, &from, ext)?.into_temp_path();
        if job.op == "join" {
            engine.join(&all, &out)?;
        } else {
            engine.apply(&job, &from, &out)?;
        }
        Ok(vec![keep(app, out, &add(""))?])
    })
    .await
}
/// What a tool shows of a file: what it is, a copy the page can play, a moment of it, or a picture.
#[tauri::command]
pub async fn island_look(
    window: WebviewWindow,
    n: usize,
    what: String,
    at: Option<f64>,
) -> Result<tauri::ipc::Response> {
    only_island(&window)?;
    let app = window.app_handle();
    let from = given(app, n)?;
    let bytes = with_engine(app, move |engine, _| {
        if what == "info" {
            return serde_json::to_vec(&engine.info(&from)?).map_err(err);
        }
        let dir = tempfile::tempdir().map_err(err)?;
        let film = what == "preview" && engine.info(&from)?.video.is_some();
        let out = dir.path().join(match what.as_str() {
            "preview" if film => "a.mp4",
            "preview" => "a.m4a",
            "frame" => "a.jpg",
            _ => "a.png",
        });
        match what.as_str() {
            "preview" => engine.preview(&from, &out)?,
            "frame" => engine.frame(&from, at.unwrap_or(0.), &out)?,
            "picture" => engine.picture(&from, &out)?,
            _ => return Err("Unknown action".into()),
        }
        std::fs::read(&out).map_err(err)
    })
    .await?;
    Ok(tauri::ipc::Response::new(bytes))
}
/// Unpacks archive `n` into a new folder next to it. The system's own tar reads ZIP, RAR, 7z and tar on
/// Windows and macOS, and keeps names with `..` or a drive from leaving that folder.
#[tauri::command]
pub async fn island_unpack(window: WebviewWindow, n: usize) -> Result<String> {
    only_island(&window)?;
    let app = window.app_handle().clone();
    let from = given(&app, n)?;
    async_runtime::spawn_blocking(move || {
        let name = from.file_name().unwrap_or_default().to_string_lossy();
        let stem = name.to_lowercase().rfind(".tar.").map_or_else(
            || {
                from.file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned()
            },
            |i| name[..i].to_owned(),
        );
        let parent = from.parent().ok_or("No folder")?;
        let work = tempfile::Builder::new()
            .prefix(".reminote-")
            .tempdir_in(parent)
            .or_else(|_| tempfile::tempdir())
            .map_err(err)?;
        let ran = media::command(&media::tar())
            .arg("-xf")
            .arg(&from)
            .arg("-C")
            .arg(work.path())
            .output()
            .map_err(err)?;
        let empty = work.path().read_dir().map_err(err)?.next().is_none();
        if !ran.status.success() || empty {
            let said = String::from_utf8_lossy(&ran.stderr);
            // It would wait for a password if it could ask.
            return Err(if said.contains("ncrypt") || said.contains("assphrase") {
                "encrypted"
            } else {
                "archive"
            }
            .into());
        }
        // An archive with one folder in it does not need another around it.
        let mut inside: Vec<_> = work.path().read_dir().map_err(err)?.flatten().collect();
        let (source, name) = if inside.len() == 1 && inside[0].path().is_dir() {
            let one = inside.remove(0);
            (one.path(), one.file_name().to_string_lossy().into_owned())
        } else {
            (work.path().to_owned(), stem)
        };
        for dir in [Some(parent.to_owned()), app.path().download_dir().ok()]
            .into_iter()
            .flatten()
        {
            let to = super::free_name(dir.join(&name));
            if std::fs::rename(&source, &to).is_ok() {
                app.state::<State>()
                    .saved
                    .lock()
                    .map_err(err)?
                    .push(to.clone());
                return Ok(to.to_string_lossy().into_owned());
            }
        }
        Err("No folder".into())
    })
    .await
    .map_err(err)?
}
/// What can make a PDF of a document here: a browser prints our own page, LibreOffice opens the file itself.
#[tauri::command]
pub async fn island_printers(window: WebviewWindow) -> Result<Value> {
    only_island(&window)?;
    Ok(json!({"page": super::print::available(), "office": super::print::office_available()}))
}
#[tauri::command]
pub async fn island_print(
    window: WebviewWindow,
    request: tauri::ipc::Request<'_>,
) -> Result<tauri::ipc::Response> {
    only_island(&window)?;
    let tauri::ipc::InvokeBody::Raw(html) = request.body() else {
        return Err("Missing contents".into());
    };
    let html = String::from_utf8(html.clone()).map_err(err)?;
    let dir = tempfile::tempdir().map_err(err)?;
    let out = dir.path().join("out.pdf");
    super::print::html_to_pdf(&html, &out).await?;
    std::fs::read(&out)
        .map(tauri::ipc::Response::new)
        .map_err(err)
}
#[tauri::command]
pub async fn island_office(window: WebviewWindow, n: usize) -> Result<tauri::ipc::Response> {
    only_island(&window)?;
    let from = given(window.app_handle(), n)?;
    let dir = tempfile::tempdir().map_err(err)?;
    let out = dir.path().join("out.pdf");
    super::print::office_to_pdf(&from, &out).await?;
    std::fs::read(&out)
        .map(tauri::ipc::Response::new)
        .map_err(err)
}
pub fn write_new(path: &Path, bytes: &[u8]) -> std::io::Result<PathBuf> {
    let mut f = std::fs::File::create_new(path)?;
    if let Err(e) = f.write_all(bytes) {
        drop(f);
        let _ = std::fs::remove_file(path);
        return Err(e);
    }
    Ok(path.to_owned())
}
/// What the island's own page asks for.
pub fn action(w: &WebviewWindow, arg: &Value) -> Result<Value> {
    let op = arg["op"].as_str().unwrap_or_default();
    #[cfg(debug_assertions)]
    eprintln!("island page: {op}");
    let app = w.app_handle();
    let shared = app.state::<State>();
    let clipboard = || arboard::Clipboard::new().map_err(err);
    match op {
        "state" => return Ok(json!(shared.keys.load(Relaxed))),
        // The dropped files are being worked on: they stay the island's until the next drop.
        "take" => {
            shared.open.store(true, Relaxed);
            shared.keys.store(0, Relaxed);
            shared.work.stop.store(false, Relaxed);
            let list = std::mem::take(&mut *shared.coming.lock().map_err(err)?);
            *shared.files.lock().map_err(err)? = list;
            shared.saved.lock().map_err(err)?.clear();
        }
        "card" => {
            place(app, w, CARD, Spot::Bottom).map_err(err)?;
            w.show().map_err(err)?;
        }
        "tools" => {
            place(app, w, TOOLS, Spot::Middle).map_err(err)?;
            w.set_focusable(true).map_err(err)?;
            w.show().map_err(err)?;
            w.set_focus().map_err(err)?;
        }
        // The result is still on screen, but another drag may open the wheel.
        "done" => {
            w.set_focusable(false).map_err(err)?;
            shared.open.store(false, Relaxed);
        }
        // Not when a new wheel took the window over meanwhile.
        "close" if shared.keys.load(Relaxed) == 0 => {
            w.hide().map_err(err)?;
            w.set_focusable(false).map_err(err)?;
            shared.open.store(false, Relaxed);
        }
        "close" => {}
        "reveal" => {
            let saved = shared.saved.lock().map_err(err)?.last().cloned();
            let path = saved.map_or_else(|| given(app, 0), Ok)?;
            tauri_plugin_opener::reveal_item_in_dir(&path).map_err(err)?;
        }
        // Only what the island itself has just written, and to the trash.
        "undo" => {
            let made = std::mem::take(&mut *shared.saved.lock().map_err(err)?);
            trash::delete_all(made.iter().filter(|p| p.exists())).map_err(err)?;
        }
        "stop" => shared.work.cancel(),
        "paths" => {
            let list = shared.files.lock().map_err(err)?;
            let text: Vec<_> = list.iter().map(|p| p.to_string_lossy()).collect();
            clipboard()?.set_text(text.join("\n")).map_err(err)?;
        }
        "text" => clipboard()?
            .set_text(arg["text"].as_str().unwrap_or_default())
            .map_err(err)?,
        // Opens text files and folders in the app's own Files screen.
        "files" => {
            let list = shared.files.lock().map_err(err)?.clone();
            super::files::opened(app, Path::new("/"), list);
        }
        _ => return Err("Unknown action".into()),
    }
    Ok(Value::Null)
}
/// Puts a picture on the clipboard: its pixels as RGBA, the size as headers.
#[tauri::command]
pub async fn island_picture(window: WebviewWindow, request: tauri::ipc::Request<'_>) -> Result<()> {
    only_island(&window)?;
    let (width, height, bytes) = pixels(&request)?;
    copy_picture(width, height, bytes)
}
pub fn pixels(request: &tauri::ipc::Request<'_>) -> Result<(usize, usize, Vec<u8>)> {
    let side = |key: &str| -> Result<usize> {
        let v = request.headers().get(key).and_then(|v| v.to_str().ok());
        v.and_then(|s| s.parse().ok()).ok_or("Missing size".into())
    };
    let (width, height) = (side("width")?, side("height")?);
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("Missing picture".into());
    };
    if width.checked_mul(height).and_then(|n| n.checked_mul(4)) != Some(bytes.len()) {
        return Err("Wrong size".into());
    }
    Ok((width, height, bytes.clone()))
}
pub fn copy_picture(width: usize, height: usize, bytes: Vec<u8>) -> Result<()> {
    let image = arboard::ImageData {
        width,
        height,
        bytes: bytes.into(),
    };
    arboard::Clipboard::new()
        .and_then(|mut c| c.set_image(image))
        .map_err(err)
}
/// Closing it from outside (Alt+F4) counts as done with the files too.
pub fn closed(app: &AppHandle) {
    let app = app.clone();
    async_runtime::spawn(async move {
        if let Some(w) = app.get_webview_window("island") {
            let _ = action(&w, &json!({"op": "close"}));
            let _ = w.emit_to("island", "island-closed", ());
        }
    });
}
#[cfg(all(feature = "smoke-test", debug_assertions))]
pub fn smoke(app: &AppHandle, arg: &Value) -> tauri::Result<()> {
    let keys = arg["keys"].as_u64().unwrap_or_default() as u8;
    let paths = vec![std::env::current_dir()?.join(arg["file"].as_str().unwrap_or_default())];
    let at = |key: &str| arg[key].as_f64().unwrap_or(230.);
    if keys != 0 {
        app.state::<State>().keys.store(keys, Relaxed);
        return show(app, keys);
    }
    let w = super::window(app, "island")?;
    let position = tauri::LogicalPosition::new(at("x"), at("y")).to_physical(w.scale_factor()?);
    dragged(
        app,
        &DragDropEvent::Enter {
            paths: paths.clone(),
            position: tauri::LogicalPosition::new(230., 230.).to_physical(w.scale_factor()?),
        },
    );
    dragged(app, &DragDropEvent::Over { position });
    dragged(app, &DragDropEvent::Drop { paths, position });
    Ok(())
}

#[cfg(windows)]
mod system {
    use super::{ALT, COMMAND, SHIFT, TAB};
    use tauri::AppHandle;
    use windows_sys::{
        Win32::UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
        w,
    };
    pub struct System;
    impl System {
        pub fn new(_: &AppHandle) -> Option<Self> {
            Some(Self)
        }
        /// Button down, something dragged, keys held.
        pub fn read(&mut self) -> (bool, bool, u8) {
            let held = |key: u16| unsafe { GetAsyncKeyState(key as i32) } < 0;
            // Also set after a press between two looks. Read every time, or an old press would count.
            let tab = unsafe { GetAsyncKeyState(VK_TAB as i32) } != 0;
            let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
            if !held(if swapped { VK_RBUTTON } else { VK_LBUTTON }) {
                return (false, false, 0);
            }
            let keys = SHIFT * held(VK_SHIFT) as u8
                + ALT * held(VK_MENU) as u8
                + COMMAND * held(VK_CONTROL) as u8
                + TAB * tab as u8;
            (true, dragging(), keys)
        }
        /// A drag looks for the window under the pointer only when the mouse moves.
        pub fn nudge(&self) {
            // A move by nothing is not passed on: one pixel there and back.
            for x in [1, -1] {
                unsafe { mouse_event(MOUSEEVENTF_MOVE, x, 0, 0, 0) };
            }
        }
    }
    /// The picture Windows draws under the pointer during a drag has a window of its own.
    fn dragging() -> bool {
        let mut last = std::ptr::null_mut();
        for _ in 0..64 {
            last = unsafe {
                FindWindowExW(
                    std::ptr::null_mut(),
                    last,
                    w!("SysDragImage"),
                    std::ptr::null(),
                )
            };
            if last.is_null() {
                return false;
            }
            if unsafe { IsWindowVisible(last) } != 0 {
                return true;
            }
        }
        false
    }
}

#[cfg(target_os = "macos")]
mod system {
    use super::{ALT, COMMAND, SHIFT, TAB};
    use objc2_app_kit::{
        NSEvent, NSEventModifierFlags, NSPasteboard, NSPasteboardNameDrag, NSPasteboardTypeFileURL,
    };
    use std::sync::mpsc;
    use tauri::AppHandle;
    pub struct System {
        app: AppHandle,
        /// Every drag writes its files to the drag pasteboard and raises its count.
        before: isize,
    }
    impl System {
        pub fn new(app: &AppHandle) -> Option<Self> {
            Some(Self {
                app: app.clone(),
                before: isize::MAX,
            })
        }
        pub fn read(&mut self) -> (bool, bool, u8) {
            let (tx, rx) = mpsc::channel();
            if self
                .app
                .run_on_main_thread(move || {
                    let _ = tx.send(look());
                })
                .is_err()
            {
                return (false, false, 0);
            }
            let Ok((down, keys, count, files)) = rx.recv() else {
                return (false, false, 0);
            };
            if !down {
                self.before = count;
            }
            (down, files && count != self.before, keys)
        }
        pub fn nudge(&self) {}
    }
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGEventSourceKeyState(source: i32, key: u16) -> bool;
    }
    const HID_STATE: i32 = 1;
    const TAB_KEY: u16 = 0x30;
    fn look() -> (bool, u8, isize, bool) {
        let down = NSEvent::pressedMouseButtons() & 1 == 1;
        let flags = NSEvent::modifierFlags_class();
        let held = |flag| flags.contains(flag) as u8;
        let keys = SHIFT * held(NSEventModifierFlags::Shift)
            + ALT * held(NSEventModifierFlags::Option)
            + COMMAND * held(NSEventModifierFlags::Command)
            + TAB * unsafe { CGEventSourceKeyState(HID_STATE, TAB_KEY) } as u8;
        let board = unsafe { NSPasteboard::pasteboardWithName(NSPasteboardNameDrag) };
        let files = down
            && board
                .types()
                .is_some_and(|types| types.containsObject(unsafe { NSPasteboardTypeFileURL }));
        (down, keys, board.changeCount(), files)
    }
}

/// X11 only: Wayland tells no program about drags in other windows.
#[cfg(target_os = "linux")]
mod system {
    use super::{ALT, COMMAND, SHIFT, TAB};
    use tauri::AppHandle;
    use x11rb::{
        connection::Connection,
        protocol::xproto::{ConnectionExt, KeyButMask},
        rust_connection::RustConnection,
    };
    pub struct System {
        x: RustConnection,
        root: u32,
        xdnd: u32,
        /// Key code of Tab, 0 when the keyboard has none.
        tab: u8,
    }
    impl System {
        pub fn new(_: &AppHandle) -> Option<Self> {
            if std::env::var_os("WAYLAND_DISPLAY").is_some() {
                return None;
            }
            let (x, screen) = x11rb::connect(None).ok()?;
            let root = x.setup().roots.get(screen)?.root;
            let xdnd = x
                .intern_atom(false, b"XdndSelection")
                .ok()?
                .reply()
                .ok()?
                .atom;
            let (first, last) = (x.setup().min_keycode, x.setup().max_keycode);
            let map = x
                .get_keyboard_mapping(first, last - first + 1)
                .ok()?
                .reply()
                .ok()?;
            let tab = map
                .keysyms
                .chunks(map.keysyms_per_keycode.max(1) as usize)
                .position(|syms| syms.contains(&0xff09))
                .map_or(0, |i| first + i as u8);
            Some(Self { x, root, xdnd, tab })
        }
        pub fn read(&mut self) -> (bool, bool, u8) {
            let Some(mask) = self
                .x
                .query_pointer(self.root)
                .ok()
                .and_then(|c| c.reply().ok())
                .map(|r| r.mask)
            else {
                return (false, false, 0);
            };
            if !mask.contains(KeyButMask::BUTTON1) {
                return (false, false, 0);
            }
            let held = |flag| mask.contains(flag) as u8;
            let keys = SHIFT * held(KeyButMask::SHIFT)
                + ALT * held(KeyButMask::MOD1)
                + COMMAND * held(KeyButMask::CONTROL)
                + TAB * self.tabbed() as u8;
            let dragged = self
                .x
                .get_selection_owner(self.xdnd)
                .ok()
                .and_then(|c| c.reply().ok())
                .is_some_and(|r| r.owner != 0);
            (true, dragged, keys)
        }
        fn tabbed(&self) -> bool {
            self.x
                .query_keymap()
                .ok()
                .and_then(|c| c.reply().ok())
                .is_some_and(|r| r.keys[self.tab as usize / 8] & (1 << (self.tab % 8)) != 0)
        }
        pub fn nudge(&self) {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const DRAG: Input = Input {
        down: true,
        drag: true,
        keys: 0,
        near: true,
        confirmed: true,
    };
    fn held(keys: u8) -> Input {
        Input { keys, ..DRAG }
    }
    #[test]
    fn opens_only_for_a_drag_with_a_shortcut() {
        let mut m = Machine::default();
        assert_eq!(
            m.step(Input {
                drag: false,
                ..held(SHIFT)
            }),
            Step::Stay
        );
        assert_eq!(m.step(DRAG), Step::Stay);
        assert_eq!(m.step(held(SHIFT)), Step::Show(SHIFT));
        // Letting the key go leaves it open; letting the files go does not.
        assert!((0..100).all(|_| m.step(DRAG) == Step::Stay));
        assert!((0..12).all(|_| m.step(Input::default()) == Step::Stay));
        assert_eq!(m.step(Input::default()), Step::Hide);
        // The key that also changes programs opens it a moment later.
        assert!((0..PATIENCE).all(|_| m.step(held(SWITCHER)) == Step::Stay));
        assert_eq!(m.step(held(SWITCHER)), Step::Show(SWITCHER));
    }
    #[test]
    fn stays_away_while_changing_programs() {
        let mut m = Machine::default();
        assert_eq!(m.step(held(SWITCHER)), Step::Stay);
        assert_eq!(m.step(held(SWITCHER | TAB)), Step::Stay);
        assert!((0..100).all(|_| m.step(held(SWITCHER)) == Step::Stay));
        assert_eq!(m.step(held(SWITCHER | SHIFT)), Step::Stay);
        assert_eq!(m.step(DRAG), Step::Stay);
        assert_eq!(m.step(held(SHIFT)), Step::Show(SHIFT));
        // With the wheel up it switches at once, and Tab takes the wheel down.
        assert_eq!(m.step(held(SWITCHER)), Step::Keys(SWITCHER));
        assert_eq!(m.step(held(SWITCHER | TAB)), Step::Hide);
        assert!((0..100).all(|_| m.step(held(SWITCHER)) == Step::Stay));
        // Tab alone means nothing.
        assert_eq!(m.step(held(SHIFT | TAB)), Step::Show(SHIFT));
    }
    #[test]
    fn the_key_pressed_last_wins() {
        let mut m = Machine::default();
        assert_eq!(m.step(held(SHIFT)), Step::Show(SHIFT));
        assert_eq!(m.step(held(SHIFT | COMMAND)), Step::Keys(COMMAND));
        assert_eq!(m.step(held(SHIFT | COMMAND)), Step::Stay);
        assert_eq!(m.step(held(7)), Step::Keys(ALT));
        // Letting go of an older one changes nothing, of the last one goes back.
        assert_eq!(m.step(held(SHIFT | ALT)), Step::Stay);
        assert_eq!(m.step(held(SHIFT)), Step::Keys(SHIFT));
    }
    #[test]
    fn keys_can_be_changed_with_a_gap() {
        let mut m = Machine::default();
        m.step(held(SHIFT));
        for key in [COMMAND, ALT, SHIFT] {
            assert!((0..20).all(|_| m.step(DRAG) == Step::Stay));
            assert_eq!(m.step(held(key)), Step::Keys(key));
        }
    }
    #[test]
    fn stays_when_the_drag_picture_goes() {
        let mut m = Machine::default();
        assert_eq!(m.step(held(SHIFT)), Step::Show(SHIFT));
        // Over the wheel Windows no longer draws what is dragged, but where the pointer is still counts.
        assert!(m.watches(true, false));
        assert!(!m.watches(false, false));
        let unseen = Input {
            drag: false,
            ..held(SHIFT)
        };
        assert!((0..500).all(|_| m.step(unseen) == Step::Stay));
        assert_eq!(
            m.step(Input {
                keys: ALT,
                ..unseen
            }),
            Step::Keys(ALT)
        );
        // The next press of the button is a new drag, or none.
        m.step(Input::default());
        let mut m = Machine::default();
        assert_eq!(m.step(unseen), Step::Stay);
    }
    #[test]
    fn leaving_it_needs_another_press() {
        let mut m = Machine::default();
        m.step(held(SHIFT));
        assert_eq!(
            m.step(Input {
                near: false,
                ..held(SHIFT)
            }),
            Step::Hide
        );
        assert_eq!(m.step(held(SHIFT)), Step::Stay);
        m.step(DRAG);
        assert_eq!(m.step(held(SHIFT)), Step::Show(SHIFT));
    }
    #[test]
    fn waits_for_the_drop_and_drops_silent_drags() {
        let mut m = Machine::default();
        m.step(held(SHIFT));
        let up = Input::default();
        assert!((0..12).all(|_| m.step(up) == Step::Stay));
        assert_eq!(m.step(up), Step::Hide);
        let silent = Input {
            confirmed: false,
            ..held(SHIFT)
        };
        assert_eq!(m.step(silent), Step::Show(SHIFT));
        assert!((0..50).all(|_| m.step(silent) == Step::Stay));
        assert_eq!(m.step(silent), Step::Hide);
        assert_eq!(m.step(silent), Step::Stay);
    }
    #[test]
    fn results_never_replace_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let first = write_new(&super::super::free_name(dir.path().join("a.png")), b"1").unwrap();
        let second = write_new(&super::super::free_name(dir.path().join("a.png")), b"2").unwrap();
        assert_ne!(first, second);
        assert_eq!(std::fs::read(first).unwrap(), b"1");
        assert!(write_new(&second, b"3").is_err());
    }
}
