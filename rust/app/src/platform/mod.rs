//! What differs between a desktop or phone and a browser. Both offer the same functions.
#[cfg(not(target_arch = "wasm32"))]
mod google;
#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(not(target_arch = "wasm32"))]
pub use native::*;
#[cfg(target_arch = "wasm32")]
mod web;
use futures_util::future::{Either, select};
use std::{pin::pin, time::Duration};
#[cfg(target_arch = "wasm32")]
pub use web::*;

/// None when it takes longer.
pub async fn within<T>(limit: Duration, work: impl Future<Output = T>) -> Option<T> {
    match select(pin!(work), pin!(sleep(limit))).await {
        Either::Left((done, _)) => Some(done),
        Either::Right(_) => None,
    }
}
