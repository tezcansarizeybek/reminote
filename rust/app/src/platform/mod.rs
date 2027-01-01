//! What differs between a desktop or phone and a browser. Both offer the same functions.
#[cfg(not(target_arch = "wasm32"))]
mod google;
#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(not(target_arch = "wasm32"))]
pub use native::*;
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
mod computer;
#[cfg(target_os = "android")]
mod no_senses;
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
mod no_windows;
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
mod senses;
#[cfg(target_arch = "wasm32")]
mod senses_web;
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub use computer::*;
#[cfg(target_os = "android")]
pub use no_senses::*;
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub use senses::*;
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
mod no_computer;
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub use no_computer::*;
#[cfg(target_arch = "wasm32")]
pub use senses_web::*;
#[cfg(target_arch = "wasm32")]
mod web;
#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub use no_windows::*;
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
mod windows;
use futures_util::future::{Either, select};
use std::{pin::pin, time::Duration};
#[cfg(target_arch = "wasm32")]
pub use web::*;
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub use windows::*;

/// None when it takes longer.
pub async fn within<T>(limit: Duration, work: impl Future<Output = T>) -> Option<T> {
    match select(pin!(work), pin!(sleep(limit))).await {
        Either::Left((done, _)) => Some(done),
        Either::Right(_) => None,
    }
}
