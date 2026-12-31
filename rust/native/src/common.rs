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
    let options = eframe::NativeOptions {
        centered: viewport.position.is_none(),
        viewport,
        // Smooth edges for everything drawn as a mesh.
        multisampling: 4,
        ..Default::default()
    };
    eframe::run_native(
        "Reminote",
        options,
        Box::new(move |cc| {
            style(&cc.egui_ctx);
            let app = make(cc);
            Ok(Box::new(Shell {
                app,
                #[cfg(debug_assertions)]
                shot: std::env::var_os("REMINOTE_SHOT").map(PathBuf::from),
                #[cfg(debug_assertions)]
                frames: 0,
            }))
        }),
    )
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
#[cfg(not(any(target_os = "macos", windows)))]
pub fn capture(_at: Option<(i32, i32)>) -> Result<Screen> {
    Err(tr(
        "Bu sistemde ekran yakalanamıyor.",
        "The screen cannot be captured on this system.",
    )
    .into())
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
pub fn copy_text(text: &str) -> Result<()> {
    Ok(arboard::Clipboard::new()?.set_text(text)?)
}

#[cfg(test)]
mod tests {
    #[test]
    fn language_picks_one_of_two() {
        assert!(["a", "b"].contains(&super::tr("a", "b")));
    }
}
