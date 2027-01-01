use super::google;
use dioxus::prelude::*;
use dioxus_native::{
    FontContext,
    winit::{dpi::LogicalSize, window::WindowAttributes},
};
use parley::fontique::Blob;
use reminote_client::{
    Config,
    store::{Sqlite, Store},
};
use std::{env::var, fs, path::PathBuf, sync::Arc};
pub use tokio::time::sleep;

pub const GOOGLE: bool = true;

/// Set while building, as for the other desktop app; a debug build can be pointed elsewhere when it starts.
pub fn config() -> Config {
    let set = |name: &str, built: Option<&str>| {
        var(name)
            .ok()
            .filter(|_| cfg!(debug_assertions))
            .or(built.map(str::to_owned))
            .filter(|v| !v.is_empty())
    };
    let site = set("REMINOTE_SITE", option_env!("REMINOTE_SITE"))
        .unwrap_or_else(|| "http://127.0.0.1:8787".into());
    Config {
        site: site.trim_end_matches('/').into(),
        api_key: set(
            "VITE_FIREBASE_API_KEY",
            option_env!("VITE_FIREBASE_API_KEY"),
        )
        .unwrap_or_else(|| "demo-key".into()),
        emulator: set(
            "REMINOTE_AUTH_EMULATOR",
            option_env!("REMINOTE_AUTH_EMULATOR"),
        ),
    }
}
#[cfg(not(target_os = "android"))]
pub(super) fn data_dir() -> PathBuf {
    var("REMINOTE_DATA_DIR")
        .map(PathBuf::from)
        .ok()
        .or_else(dirs::data_dir)
        .unwrap_or_else(std::env::temp_dir)
        .join("dev.reminote.app")
}
/// Only this app can read its own folder there.
#[cfg(target_os = "android")]
pub(super) fn data_dir() -> PathBuf {
    dioxus_native::current_android_app()
        .internal_data_path()
        .unwrap_or_else(std::env::temp_dir)
}
pub async fn open_store() -> Result<Box<dyn Store>, String> {
    match Sqlite::open(&data_dir().join("records.db")) {
        Ok(store) => Ok(Box::new(store)),
        Err(e) => Err(format!("{e:?}")),
    }
}
/// Small things this device remembers, each in a file of its own.
pub fn kept(name: &str) -> Option<String> {
    fs::read_to_string(data_dir().join(name)).ok()
}
pub fn keep(name: &str, text: &str) {
    // Done again next time when it cannot be kept.
    let _ = fs::write(data_dir().join(name), text);
}
pub fn forget(name: &str) {
    let _ = fs::remove_file(data_dir().join(name));
}
/// The window's own system says nothing of being covered.
pub fn hidden() -> bool {
    false
}
/// Files the user picks, with their names. Endings without a dot; none for any file.
#[cfg(not(target_os = "android"))]
pub async fn pick(endings: &[&str], many: bool) -> Vec<(String, Vec<u8>)> {
    let mut asked = rfd::AsyncFileDialog::new();
    if !endings.is_empty() {
        asked = asked.add_filter(endings.join(", "), endings);
    }
    let chosen = if many {
        asked.pick_files().await.unwrap_or_default()
    } else {
        asked.pick_file().await.into_iter().collect()
    };
    let mut files = vec![];
    for f in chosen {
        // One that cannot be read comes without contents, and is refused like any empty file.
        files.push((f.file_name(), fs::read(f.path()).unwrap_or_default()));
    }
    files
}
/// Asks where to, and writes the file. Ok(false) when the user thought better of it.
#[cfg(not(target_os = "android"))]
pub async fn offer(name: &str, _mime: &str, bytes: Vec<u8>) -> Result<bool, String> {
    let Some(to) = rfd::AsyncFileDialog::new()
        .set_file_name(name)
        .save_file()
        .await
    else {
        return Ok(false);
    };
    fs::write(to.path(), bytes)
        .map(|()| true)
        .map_err(|e| e.to_string())
}
#[cfg(target_os = "android")]
pub async fn pick(_endings: &[&str], _many: bool) -> Vec<(String, Vec<u8>)> {
    vec![]
}
#[cfg(target_os = "android")]
pub async fn offer(_name: &str, _mime: &str, _bytes: Vec<u8>) -> Result<bool, String> {
    Err("Not on a phone yet".into())
}
#[cfg(target_os = "android")]
pub fn copy(_text: &str) -> bool {
    false
}
/// A page of a PDF as the address of a picture, and how many pages there are. None when it cannot be read.
pub async fn pdf_page(file: Arc<Vec<u8>>, n: usize) -> Option<(String, usize)> {
    use base64::{Engine, prelude::BASE64_STANDARD};
    use hayro::{PixmapSettings, RenderCache, RenderSettings, hayro_syntax::Pdf, render};
    let draw = move || {
        let pdf = Pdf::new(file).ok()?;
        let page = pdf.pages().get(n)?;
        let (width, height) = page.render_dimensions();
        // Sharp at the width of the sheet, also on a dense screen; a poster must not fill the memory.
        let scale = (1500. / width.max(1.)).min(4000. / height.max(1.));
        let size = PixmapSettings {
            x_scale: scale,
            y_scale: scale,
            bg_color: hayro::vello_cpu::color::palette::css::WHITE,
        };
        let picture = render(
            page,
            &RenderCache::new(),
            &Default::default(),
            &RenderSettings::default(),
            &size,
        );
        let png = BASE64_STANDARD.encode(picture.into_png().ok()?);
        Some((format!("data:image/png;base64,{png}"), pdf.pages().len()))
    };
    // A broken file may make the renderer give up: that ends only its own thread.
    tokio::task::spawn_blocking(draw).await.ok().flatten()
}
/// Only a browser shows a file by itself.
pub fn address(_bytes: &[u8], _mime: &str) -> Option<String> {
    None
}
pub fn forget_address(_address: &str) {}
/// Only a browser says where the caret is.
pub fn caret(_id: &str) -> Option<(usize, usize)> {
    None
}
pub fn set_caret(_id: &'static str, _text: String, _from: usize, _to: usize) {}
pub fn may_ask_to_notify() -> bool {
    false
}
pub async fn ask_to_notify() {}
/// Off the window's thread: the system can take its time.
#[cfg(not(target_os = "android"))]
pub fn notify(title: &str, body: &str) {
    let mut note = notify_rust::Notification::new();
    note.appname("Reminote").summary(title).body(body);
    std::thread::spawn(move || {
        if let Err(e) = note.show() {
            eprintln!("No notification: {e}");
        }
    });
}
#[cfg(target_os = "android")]
pub fn notify(_title: &str, _body: &str) {}
pub async fn google_token() -> Option<String> {
    google::id_token(&config().site).await
}
/// The system's fonts and one of dots: the renderer shows passwords as they are typed (fixed in its next
/// version), so app.css has them written in that font.
fn fonts() -> FontContext {
    let mut fonts = FontContext::new();
    let dots: &'static [u8] = include_bytes!("../../assets/dots.ttf");
    fonts
        .collection
        .register_fonts(Blob::new(Arc::new(dots)), None);
    fonts
}
pub fn launch(app: fn() -> Element) {
    // Requests run on it; the window itself stays on this thread.
    let runtime = tokio::runtime::Runtime::new().expect("no threads");
    let _entered = runtime.enter();
    let window = WindowAttributes::default()
        .with_title("Reminote")
        .with_surface_size(LogicalSize::new(1100., 760.));
    let config = dioxus_native::Config::new()
        .with_window_attributes(window)
        .with_font_ctx(fonts());
    dioxus_native::launch_cfg(app, vec![], vec![Box::new(config)]);
}
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(android: dioxus_native::AndroidApp) {
    dioxus_native::set_android_app(android);
    crate::run();
}
