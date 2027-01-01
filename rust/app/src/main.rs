//! Reminote without a webview: the web client's look and texts, drawn by Blitz.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod google;
mod home;
mod language;
mod session;
mod sign_in;

use dioxus::prelude::*;
use dioxus_native::{
    FontContext,
    winit::{dpi::LogicalSize, window::WindowAttributes},
};
use language::t;
use parley::fontique::Blob;
use reminote_client::{Client, Config, store::Sqlite};
use session::{Account, Screen};
use std::{env::var, path::PathBuf, rc::Rc, sync::Arc};

const STYLES: [&str; 4] = [
    include_str!("../../../web/src/style.css"),
    include_str!("../../../web/src/components.css"),
    include_str!("../../../web/src/pages.css"),
    include_str!("app.css"),
];

/// Set while building, as for the other desktop app; a debug build can be pointed elsewhere when it starts.
fn config() -> Config {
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
        emulator: set("REMINOTE_AUTH_EMULATOR", None),
    }
}
fn data_dir() -> PathBuf {
    var("REMINOTE_DATA_DIR")
        .map(PathBuf::from)
        .ok()
        .or_else(dirs::data_dir)
        .unwrap_or_else(std::env::temp_dir)
        .join("dev.reminote.app")
}
/// The system's fonts and one of dots: the renderer shows passwords as they are typed (fixed in its next
/// version), so app.css has them written in that font.
fn fonts() -> FontContext {
    let mut fonts = FontContext::new();
    let dots: &'static [u8] = include_bytes!("../assets/dots.ttf");
    fonts
        .collection
        .register_fonts(Blob::new(Arc::new(dots)), None);
    fonts
}
fn main() {
    // Requests run on it; the window itself stays on this thread.
    let runtime = tokio::runtime::Runtime::new().expect("no threads");
    let _entered = runtime.enter();
    let window = WindowAttributes::default()
        .with_title("Reminote")
        .with_surface_size(LogicalSize::new(1100., 760.));
    let config = dioxus_native::Config::new()
        .with_window_attributes(window)
        .with_font_ctx(fonts());
    dioxus_native::launch_cfg(App, vec![], vec![Box::new(config)]);
}

#[component]
fn App() -> Element {
    let account = use_hook(|| {
        let store = Sqlite::open(&data_dir().join("records.db")).map_err(|e| format!("{e:?}"))?;
        Client::new(config(), Box::new(store))
            .map(|c| Account::new(Rc::new(c)))
            .map_err(|e| format!("{e:?}"))
    });
    rsx! {
        for css in STYLES { style { {css} } }
        div { dir: if language::right_to_left() { "rtl" } else { "ltr" }, lang: language::current(),
            match account {
                Ok(account) => rsx! { Signed { account } },
                // Another copy of the app, a full disk, a folder that cannot be written
                Err(e) => rsx! { sign_in::Message { title: "Reminote", text: e } },
            }
        }
    }
}
#[component]
fn Signed(account: Account) -> Element {
    let account = use_context_provider(|| account);
    use_future(move || account.run());
    match (account.screen)() {
        Screen::Opening => {
            rsx! { sign_in::Message { title: t("main.aciliyor"), text: t("main.sifreli_kayitlariniz_hazirlaniyor") } }
        }
        Screen::Moving(percent) => rsx! {
            sign_in::Message { title: language::with("main.veriler_tasiniyor", percent), text: t("main.tasima_bir_kez") }
        },
        Screen::Failed(text) => {
            rsx! { sign_in::Message { title: t("main.baglanti_kurulamadi"), text: t(text), retry: true } }
        }
        Screen::SignIn => rsx! { sign_in::SignInForm {} },
        Screen::Key => rsx! { sign_in::KeyForm {} },
        Screen::Home => rsx! { home::Home {} },
    }
}
