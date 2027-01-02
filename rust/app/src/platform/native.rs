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

pub fn has_google() -> bool {
    true
}
/// Ads are for the website only.
pub const ON_SITE: fn() -> bool = || false;
pub fn leave_for(_address: &str) {}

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
pub(super) fn data_dir() -> PathBuf {
    var("REMINOTE_DATA_DIR")
        .map(PathBuf::from)
        .ok()
        .or_else(dirs::data_dir)
        .unwrap_or_else(std::env::temp_dir)
        .join("dev.reminote.app")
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
/// The window tells of keys only what has the keyboard, so there is no key for the search.
pub fn search_by_key() {}
pub fn hidden() -> bool {
    false
}
/// Files the user picks, with their names. Endings without a dot; none for any file.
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
/// A page of a PDF as the address of a picture, and how many pages there are. None when it cannot be read.
pub async fn pdf_page(file: Arc<Vec<u8>>, n: usize) -> Option<(String, usize)> {
    use base64::{Engine, prelude::BASE64_STANDARD};
    let draw = move || {
        let document = reminote_local::pages::Document::open(file.to_vec())?;
        let mut png = std::io::Cursor::new(vec![]);
        document
            .page(n, 1500.)?
            .write_to(&mut png, image::ImageFormat::Png)
            .ok()?;
        let png = BASE64_STANDARD.encode(png.into_inner());
        Some((format!("data:image/png;base64,{png}"), document.count()))
    };
    // A broken file may make the renderer give up: that ends only its own thread.
    tokio::task::spawn_blocking(draw).await.ok().flatten()
}
/// Only a browser shows a file by itself.
pub fn address(_bytes: &[u8], _mime: &str) -> Option<String> {
    None
}
pub fn forget_address(_address: &str) {}
/// What is selected in a text area, in characters.
pub fn caret(id: &str) -> Option<(usize, usize)> {
    blitz_dom::caret::selected(id)
}
pub fn set_caret(id: &str, text: &str, from: usize, to: usize) {
    blitz_dom::caret::select(id, text, from, to);
}
/// What is around the text area scrolls until its caret is seen.
pub fn show_caret(id: &str) {
    blitz_dom::caret::show(id);
}
/// Called while a key is handled: the text becomes this at once, with these characters selected.
pub fn key_writes(text: &str, from: usize, to: usize) {
    blitz_dom::caret::key_writes(text, from, to);
}
/// The character of a text area that was pressed last.
pub fn pressed(id: &str) -> Option<usize> {
    blitz_dom::caret::pressed(id)
}
pub fn may_ask_to_notify() -> bool {
    false
}
pub async fn ask_to_notify() {}
/// A computer's system rings nothing for an app that is closed.
pub const RINGS_AHEAD: bool = false;
pub fn ring_ahead(_list: &str) {}
/// Off the window's thread: the system can take its time.
pub fn notify(title: &str, body: &str) {
    let mut note = notify_rust::Notification::new();
    note.appname("Reminote").summary(title).body(body);
    std::thread::spawn(move || {
        if let Err(e) = note.show() {
            eprintln!("No notification: {e}");
        }
    });
}
pub async fn google_token(scopes: &str) -> Option<String> {
    google::token(&config().site, scopes).await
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

#[cfg(test)]
mod tests {
    /// rust/vendor/blitz-dom: the released version panics here, which took the whole window down.
    #[test]
    fn a_button_may_come_and_go_at_once() {
        use blitz_dom::{BaseDocument, DocumentConfig, qual_name};
        let mut doc = BaseDocument::new(DocumentConfig::default());
        let root = doc.root_node().id;
        let mut changes = doc.mutate();
        let button = changes.create_element(qual_name!("button", html), vec![]);
        changes.append_children(root, &[button]);
        changes.remove_and_drop_node(button);
        drop(changes);
    }
}
