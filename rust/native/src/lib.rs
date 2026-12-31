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
#[cfg(feature = "desk")]
pub mod launcher;
pub mod overlay;
#[cfg(feature = "snip")]
pub mod snip;

/// Opens one window and returns when it is closed.
pub fn run(kind: &str) -> common::Result<()> {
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
        #[cfg(feature = "desk")]
        "launcher" => launcher::open(),
        #[cfg(feature = "snip")]
        "snip" => snip::open(),
        _ => Err("aquarium | baby | clip | color | color-pick | launcher | snip".into()),
    }
}
