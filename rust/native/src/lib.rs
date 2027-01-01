//! Reminote's windows that need no web view. Each runs as a process of its own (`reminote-native
//! aquarium`), so it takes memory only while it is open. They are eframe apps in a library: AImece, which
//! uses the same version, can show them as well.
#[cfg(feature = "aquarium")]
pub mod aquarium;
#[cfg(feature = "baby")]
pub mod baby;
#[cfg(feature = "desk")]
pub mod clip;
#[cfg(feature = "desk")]
pub mod color;
pub mod common;
#[cfg(feature = "media")]
pub mod cut;
#[cfg(feature = "ink")]
pub mod ink;
#[cfg(feature = "desk")]
pub mod launcher;
#[cfg(feature = "media")]
pub mod media;
pub mod overlay;
#[cfg(feature = "picture")]
pub mod picture;
#[cfg(feature = "media")]
pub mod player;
#[cfg(feature = "media")]
pub mod record;
#[cfg(feature = "snip")]
pub mod snip;

/// Opens one window, with a file in it where that makes sense, and returns when it is closed.
pub fn run(kind: &str, file: Option<std::path::PathBuf>) -> common::Result<()> {
    // The file dialogs of Linux talk over D-Bus and need this to be there.
    #[cfg(all(feature = "ink", target_os = "linux"))]
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()?;
    #[cfg(all(feature = "ink", target_os = "linux"))]
    let _inside = runtime.enter();
    match kind {
        #[cfg(feature = "aquarium")]
        "aquarium" => aquarium::open(),
        #[cfg(feature = "baby")]
        "baby" => baby::open(),
        #[cfg(feature = "desk")]
        "clip" => clip::open(),
        #[cfg(feature = "desk")]
        "color" => color::open(),
        #[cfg(feature = "desk")]
        "color-pick" => color::pick(),
        #[cfg(feature = "media")]
        "cut" => cut::open(file),
        #[cfg(feature = "desk")]
        "launcher" => launcher::open(),
        #[cfg(feature = "picture")]
        "picture" => picture::open(file),
        #[cfg(feature = "media")]
        "player" => player::open(file),
        #[cfg(feature = "media")]
        "record" => record::open(),
        #[cfg(feature = "snip")]
        "snip" => snip::open(),
        _ => Err("aquarium | baby | clip | color | color-pick | cut | launcher | picture | player | record | snip".into()),
    }
}
