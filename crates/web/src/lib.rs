#![forbid(unsafe_code)]
//! Linterna in the browser.

use wasm_bindgen::prelude::wasm_bindgen;

#[wasm_bindgen]
pub fn answer() -> u32 {
    42
}
