//! What the windows share: language, saved state, looks and pictures of the screen.
use eframe::egui::{self, Color32, CornerRadius, Stroke, ViewportBuilder};
use serde::{Serialize, de::DeserializeOwned};
use std::{path::PathBuf, sync::OnceLock};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

pub const BRAND: Color32 = Color32::from_rgb(51, 80, 196);

pub fn turkish() -> bool {
    static TR: OnceLock<bool> = OnceLock::new();
    *TR.get_or_init(|| match std::env::var("REMINOTE_LANG") {
        Ok(lang) => lang.starts_with("tr"),
        Err(_) => sys_locale::get_locale().is_some_and(|l| l.to_lowercase().starts_with("tr")),
    })
}
/// The Turkish or the English text.
pub fn tr<'a>(turkish_text: &'a str, english: &'a str) -> &'a str {
    if turkish() { turkish_text } else { english }
}

/// The desktop app's own folder, which it hands over; the same place without it.
pub fn data_dir() -> Result<PathBuf> {
    let dir = match std::env::var_os("REMINOTE_DATA_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => dirs::data_dir()
            .ok_or("No data folder")?
            .join("dev.reminote.desktop"),
    };
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}
/// Seconds since 1970.
pub fn now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0., |d| d.as_secs_f64())
}
/// A saved state, or None when there is none. One that cannot be read is put aside, not overwritten.
pub fn load<T: DeserializeOwned>(name: &str) -> Option<T> {
    let path = data_dir().ok()?.join(name);
    let bytes = std::fs::read(&path).ok()?;
    match serde_json::from_slice(&bytes) {
        Ok(value) => Some(value),
        Err(error) => {
            eprintln!("{name}: {error}");
            let _ = std::fs::rename(&path, path.with_extension("broken"));
            None
        }
    }
}
/// Written next to the old one first, so that a crash never leaves half a file.
pub fn save<T: Serialize>(name: &str, value: &T) -> Result<()> {
    let path = data_dir()?.join(name);
    let fresh = path.with_extension("new");
    std::fs::write(&fresh, serde_json::to_vec(value)?)?;
    std::fs::rename(fresh, path)?;
    Ok(())
}
/// Held while a window is open: two of them would overwrite each other's state. When one is open already
/// it comes to the front and the answer is None.
pub fn only_one(kind: &str, _title: &str) -> Result<Option<std::fs::File>> {
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(data_dir()?.join(format!("{kind}.lock")))?;
    if lock.try_lock().is_ok() {
        return Ok(Some(lock));
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            FindWindowW, SW_RESTORE, SetForegroundWindow, ShowWindow,
        };
        let title: Vec<u16> = _title.encode_utf16().chain([0]).collect();
        unsafe {
            // The class is winit's.
            let window = FindWindowW(windows_sys::w!("Window Class"), title.as_ptr());
            if !window.is_null() {
                ShowWindow(window, SW_RESTORE);
                SetForegroundWindow(window);
            }
        }
    }
    Ok(None)
}
/// This program's window; call it from the thread that draws.
#[cfg(windows)]
pub fn own_window() -> Option<windows_sys::Win32::Foundation::HWND> {
    use windows_sys::{
        Win32::{
            Foundation::{HWND, LPARAM},
            System::Threading::GetCurrentThreadId,
            UI::WindowsAndMessaging::{EnumThreadWindows, GetClassNameW},
        },
        core::BOOL,
    };
    unsafe extern "system" fn look(window: HWND, found: LPARAM) -> BOOL {
        let mut name = [0u16; 32];
        let length = unsafe { GetClassNameW(window, name.as_mut_ptr(), 32) };
        if String::from_utf16_lossy(&name[..length.max(0) as usize]) != "Window Class" {
            return 1;
        }
        unsafe { *(found as *mut HWND) = window };
        0
    }
    let mut found: HWND = std::ptr::null_mut();
    unsafe { EnumThreadWindows(GetCurrentThreadId(), Some(look), &raw mut found as LPARAM) };
    (!found.is_null()).then_some(found)
}

pub fn window(title: &str, size: [f32; 2]) -> ViewportBuilder {
    ViewportBuilder::default()
        .with_title(title)
        .with_inner_size(size)
        .with_icon(
            eframe::icon_data::from_png_bytes(include_bytes!(
                "../../../assets/branding/app-icon.png"
            ))
            .unwrap_or_default(),
        )
}
/// Shows an app in a window until it is closed.
pub fn show<A: eframe::App + 'static>(
    viewport: ViewportBuilder,
    make: impl FnOnce(&eframe::CreationContext) -> A + 'static,
) -> Result<()> {
    let make = std::rc::Rc::new(std::cell::Cell::new(Some(make)));
    let open = |samples| {
        let (make, viewport) = (make.clone(), viewport.clone());
        let options = eframe::NativeOptions {
            centered: viewport.position.is_none(),
            viewport,
            multisampling: samples,
            ..Default::default()
        };
        eframe::run_native(
            "Reminote",
            options,
            Box::new(move |cc| {
                style(&cc.egui_ctx);
                let app = make.take().ok_or("The window was made already")?(cc);
                Ok(Box::new(Shell {
                    app,
                    #[cfg(debug_assertions)]
                    shot: std::env::var_os("REMINOTE_SHOT").map(PathBuf::from),
                    #[cfg(debug_assertions)]
                    frames: 0,
                }))
            }),
        )
    };
    // Four samples give smooth edges to everything drawn as a mesh. Virtual machines and remote desktops
    // may not have them.
    match open(4) {
        Err(eframe::Error::NoGlutinConfigs(..)) => open(0),
        done => done,
    }
    .map_err(|error| error.to_string().into())
}
/// Draws the next picture of something that always moves. The rate is held down, because such a window stays
/// open for hours: `rate` a second in front, ten behind other windows and one while minimized.
pub fn animate(ctx: &egui::Context, rate: f32) {
    let (focused, minimized, frame) = ctx.input(|i| {
        (
            i.focused,
            i.viewport().minimized == Some(true),
            i.predicted_dt,
        )
    });
    let rate = match (minimized, focused) {
        (true, _) => 1.,
        (_, true) => rate,
        _ => 10.,
    };
    // egui wakes up one expected frame early.
    ctx.request_repaint_after(std::time::Duration::from_secs_f32(1. / rate + frame));
}
fn style(ctx: &egui::Context) {
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8., 8.);
        s.spacing.button_padding = egui::vec2(10., 6.);
        let v = &mut s.visuals;
        v.selection.bg_fill = BRAND;
        v.selection.stroke = Stroke::new(1_f32, Color32::WHITE);
        v.window_corner_radius = CornerRadius::same(12);
        for w in [
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
            &mut v.widgets.noninteractive,
        ] {
            w.corner_radius = CornerRadius::same(8);
        }
    });
}

/// In debug builds `REMINOTE_SHOT=file.png` writes a picture of the window after `REMINOTE_SHOT_FRAMES`
/// frames (90 without it) and closes it: the way to look at a window in a test.
struct Shell<A> {
    app: A,
    #[cfg(debug_assertions)]
    shot: Option<PathBuf>,
    #[cfg(debug_assertions)]
    frames: u32,
}
impl<A: eframe::App> eframe::App for Shell<A> {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.app.update(ctx, frame);
        #[cfg(debug_assertions)]
        if let Some(path) = &self.shot {
            self.frames += 1;
            let wanted = std::env::var("REMINOTE_SHOT_FRAMES")
                .ok()
                .and_then(|n| n.parse().ok())
                .unwrap_or(90);
            if self.frames == wanted {
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
            }
            let picture = ctx.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Screenshot { image, .. } => Some(image.clone()),
                    _ => None,
                })
            });
            if let Some(p) = picture {
                let bytes: Vec<u8> = p.pixels.iter().flat_map(|c| c.to_array()).collect();
                let [w, h] = p.size;
                if let Err(e) =
                    image::save_buffer(path, &bytes, w as u32, h as u32, image::ColorType::Rgba8)
                {
                    eprintln!("shot: {e}");
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            ctx.request_repaint();
        }
    }
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        self.app.clear_color(visuals)
    }
    fn on_exit(&mut self, gl: Option<&eframe::glow::Context>) {
        self.app.on_exit(gl);
    }
}

/// A picture of one screen and where that screen is, in pixels.
pub struct Screen {
    pub x: i32,
    pub y: i32,
    pub scale: f32,
    pub picture: image::RgbaImage,
}
/// The screen at a point given in pixels, or the first one.
#[cfg(any(target_os = "macos", windows))]
pub fn capture(at: Option<(i32, i32)>) -> Result<Screen> {
    let monitor = match at.and_then(|(x, y)| xcap::Monitor::from_point(x, y).ok()) {
        Some(m) => m,
        None => xcap::Monitor::all()?
            .into_iter()
            .next()
            .ok_or("No screen")?,
    };
    let image = monitor.capture_image()?;
    let (width, height) = (image.width(), image.height());
    let mut picture = image::RgbaImage::from_raw(width, height, image.into_raw())
        .ok_or("Unknown screen format")?;
    picture.pixels_mut().for_each(|p| p[3] = 255);
    Ok(Screen {
        x: monitor.x()?,
        y: monitor.y()?,
        scale: monitor.scale_factor()?,
        picture,
    })
}
#[cfg(target_os = "linux")]
pub fn capture(at: Option<(i32, i32)>) -> Result<Screen> {
    use x11rb::{
        connection::Connection,
        protocol::xproto::{ConnectionExt, ImageFormat},
    };
    let no = || {
        tr(
            "Ekran yalnızca X11 oturumunda yakalanabilir.",
            "The screen can only be captured in an X11 session.",
        )
    };
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        return Err(no().into());
    }
    let all = screens();
    let (x, y, w, h) = at
        .and_then(|(x, y)| {
            all.iter()
                .find(|s| (s.0..s.0 + s.2).contains(&x) && (s.1..s.1 + s.3).contains(&y))
        })
        .or(all.first())
        .copied()
        .ok_or_else(no)?;
    let (x11, at) = x11rb::connect(None)?;
    let screen = &x11.setup().roots[at];
    let image = x11
        .get_image(
            ImageFormat::Z_PIXMAP,
            screen.root,
            x as i16,
            y as i16,
            w as u16,
            h as u16,
            !0,
        )?
        .reply()?;
    if image.data.len() != (w * h * 4) as usize {
        return Err("Unknown screen format".into());
    }
    let pixels = image
        .data
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| [p[2], p[1], p[0], 255])
        .collect();
    Ok(Screen {
        x,
        y,
        scale: 1.,
        picture: image::RgbaImage::from_raw(w as u32, h as u32, pixels)
            .ok_or("Unknown screen format")?,
    })
}
#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
pub fn capture(_at: Option<(i32, i32)>) -> Result<Screen> {
    Err("No screen".into())
}
/// Left, top, width and height of every screen in pixels, the main one first.
pub fn screens() -> Vec<(i32, i32, i32, i32)> {
    #[cfg(any(target_os = "macos", windows))]
    {
        xcap::Monitor::all()
            .unwrap_or_default()
            .iter()
            .filter_map(|m| {
                // macOS counts in points, a recording in pixels.
                let scale = if cfg!(target_os = "macos") {
                    m.scale_factor().ok()?
                } else {
                    1.
                };
                let size = |n: u32| (n as f32 * scale).round() as i32;
                Some((
                    m.x().ok()?,
                    m.y().ok()?,
                    size(m.width().ok()?),
                    size(m.height().ok()?),
                ))
            })
            .collect()
    }
    #[cfg(target_os = "linux")]
    {
        use x11rb::{connection::Connection, protocol::randr::ConnectionExt};
        let ask = || -> Result<Vec<_>> {
            let (x11, at) = x11rb::connect(None)?;
            let root = x11.setup().roots[at].root;
            let mut all = x11.randr_get_monitors(root, true)?.reply()?.monitors;
            all.sort_by_key(|m| !m.primary);
            Ok(all
                .iter()
                .map(|m| (m.x as i32, m.y as i32, m.width as i32, m.height as i32))
                .collect())
        };
        ask().unwrap_or_default()
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    {
        vec![]
    }
}
/// Lines the desktop app sends while the window is open.
pub fn orders(ctx: &egui::Context) -> std::sync::mpsc::Receiver<String> {
    let (to, orders) = std::sync::mpsc::channel();
    if std::env::var_os("REMINOTE_ORDERS").is_some() {
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            for line in std::io::stdin().lines().map_while(std::result::Result::ok) {
                if to.send(line).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
    }
    orders
}
/// The window comes to the front.
pub fn to_front(ctx: &egui::Context) {
    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
}
/// Left, top and width of the screen at a point, and its scale.
#[cfg(any(target_os = "macos", windows))]
pub fn capture_area(at: Option<(i32, i32)>) -> Option<(f32, f32, f32, f32)> {
    let (x, y) = at.unwrap_or_default();
    let m = xcap::Monitor::from_point(x, y).ok()?;
    // macOS counts in points already.
    let scale = if cfg!(target_os = "macos") {
        1.
    } else {
        m.scale_factor().ok()?
    };
    Some((
        m.x().ok()? as f32,
        m.y().ok()? as f32,
        m.width().ok()? as f32,
        scale,
    ))
}
#[cfg(not(any(target_os = "macos", windows)))]
pub fn capture_area(_at: Option<(i32, i32)>) -> Option<(f32, f32, f32, f32)> {
    None
}
/// Where the pointer is on the whole desktop, in pixels.
pub fn pointer() -> Option<(i32, i32)> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::{Foundation::POINT, UI::WindowsAndMessaging::GetCursorPos};
        let mut p = POINT { x: 0, y: 0 };
        if unsafe { GetCursorPos(&mut p) } != 0 {
            return Some((p.x, p.y));
        }
    }
    None
}
/// Asks where to save. In debug builds `REMINOTE_SAVE_AS=file` answers instead of the user.
#[cfg(feature = "ink")]
pub fn ask_where(dir: &std::path::Path, name: &str, kind: &str, ext: &str) -> Option<PathBuf> {
    #[cfg(debug_assertions)]
    if let Some(path) = std::env::var_os("REMINOTE_SAVE_AS") {
        return Some(PathBuf::from(path).with_extension(ext));
    }
    let mut path = rfd::FileDialog::new()
        .add_filter(kind, &[ext])
        .set_directory(dir)
        .set_file_name(format!("{name}.{ext}"))
        .save_file()?;
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(ext))
    {
        path.as_mut_os_string().push(format!(".{ext}"));
    }
    Some(path)
}
/// Opens another of these windows with a file in it.
pub fn open_with(kind: &str, path: &std::path::Path) -> Result<()> {
    let mut child = std::process::Command::new(std::env::current_exe()?)
        .arg(kind)
        .arg(path)
        .stdin(std::process::Stdio::null())
        .env_remove("REMINOTE_ORDERS")
        .spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}
/// Shows a file in its folder.
pub fn reveal(path: &std::path::Path) -> Result<()> {
    use std::process::Command;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Explorer reads the quotes itself.
        Command::new("explorer.exe")
            .raw_arg(format!("/select,\"{}\"", path.display()))
            .spawn()?;
    }
    #[cfg(target_os = "macos")]
    Command::new("open").arg("-R").arg(path).spawn()?;
    #[cfg(not(any(windows, target_os = "macos")))]
    Command::new("xdg-open")
        .arg(path.parent().unwrap_or(path))
        .spawn()?;
    Ok(())
}
pub fn copy_text(text: &str) -> Result<()> {
    Ok(arboard::Clipboard::new()?.set_text(text)?)
}

#[cfg(test)]
mod tests {
    #[test]
    fn language_picks_one_of_two() {
        assert!(["a", "b"].contains(&super::tr("a", "b")));
    }

    /// A symbol the built-in font lacks would show as an empty square.
    #[test]
    fn symbols_can_be_drawn() {
        use eframe::egui;
        let sources = [
            include_str!("aquarium.rs"),
            include_str!("baby/mod.rs"),
            include_str!("baby/games.rs"),
            include_str!("clip.rs"),
            include_str!("color.rs"),
            include_str!("cut/mod.rs"),
            include_str!("cut/timeline.rs"),
            include_str!("launcher.rs"),
            include_str!("media/mod.rs"),
            include_str!("picture/canvas.rs"),
            include_str!("picture/mod.rs"),
            include_str!("player.rs"),
            include_str!("record.rs"),
            include_str!("snip/mod.rs"),
            include_str!("snip/ui.rs"),
        ];
        let ctx = egui::Context::default();
        let mut missing = String::new();
        let _ = ctx.run(Default::default(), |ctx| {
            ctx.fonts(|f| {
                let font = egui::FontId::proportional(14.);
                let symbols = sources
                    .iter()
                    .flat_map(|s| s.chars())
                    .filter(|c| *c as u32 > 0x2000 && *c != '\u{feff}');
                missing.extend(symbols.filter(|c| !f.has_glyph(&font, *c)));
            });
        });
        assert_eq!(missing, "");
    }
}
