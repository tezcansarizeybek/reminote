//! What differs between a computer and a browser; a phone shows the browser's (rust/app/android). Both offer the same
//! functions.
#[cfg(not(target_arch = "wasm32"))]
mod computer;
#[cfg(not(target_arch = "wasm32"))]
mod google;
#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(target_arch = "wasm32")]
mod no_computer;
#[cfg(target_arch = "wasm32")]
mod no_windows;
#[cfg(not(target_arch = "wasm32"))]
mod senses;
#[cfg(target_arch = "wasm32")]
mod senses_web;
#[cfg(target_arch = "wasm32")]
mod web;
#[cfg(not(target_arch = "wasm32"))]
mod windows;
use futures_util::future::{Either, select};
use std::{pin::pin, time::Duration};
#[cfg(not(target_arch = "wasm32"))]
pub use {computer::*, native::*, senses::*, windows::*};
#[cfg(target_arch = "wasm32")]
pub use {no_computer::*, no_windows::*, senses_web::*, web::*};

/// None when it takes longer.
pub async fn within<T>(limit: Duration, work: impl Future<Output = T>) -> Option<T> {
    match select(pin!(work), pin!(sleep(limit))).await {
        Either::Left((done, _)) => Some(done),
        Either::Right(_) => None,
    }
}
