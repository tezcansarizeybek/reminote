//! Models that run on this device: what a picture says and what was said. Nothing leaves it.
pub mod cuts;
#[cfg(feature = "fetch")]
pub mod fetch;
#[cfg(feature = "pages")]
pub mod pages;
#[cfg(feature = "picture")]
pub mod picture;
#[cfg(feature = "speech")]
pub mod speech;
