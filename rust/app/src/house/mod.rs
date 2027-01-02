//! The household: shopping, the fridge, money, habits and counted days.
pub mod barcode;
pub mod counters;
// Until the model runs in the window too
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod detect;
pub mod documents;
pub mod elapsed;
pub mod expenses;
pub mod food;
pub mod found;
pub mod habit;
pub mod habits;
pub mod meals;
pub mod money;
pub mod recipes;
pub mod recurring;
#[cfg(target_arch = "wasm32")]
mod scan;
pub mod statement;
pub mod stock;
