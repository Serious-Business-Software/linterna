#![forbid(unsafe_code)]
//! Linterna in the browser: the same game, the same simulation, drawn into a canvas with wgpu (WebGPU, or WebGL2 as
//! the fallback) on winit's web event loop.

#[cfg(target_arch = "wasm32")]
mod gfx;
#[cfg(target_arch = "wasm32")]
mod player;

use wasm_bindgen::prelude::wasm_bindgen;

/// Games that can be played in the browser.
pub const GAMES: &[&str] = &["pong"];

/// Plays `game` in the canvas with the given id. Returns at once; the game runs on the browser's event loop.
#[wasm_bindgen]
pub fn start(canvas_id: &str, game: &str, seed: u32) -> Result<(), wasm_bindgen::JsValue> {
    #[cfg(target_arch = "wasm32")]
    let result = player::start(canvas_id, game, seed).map_err(|e| format!("{e:#}").into());
    #[cfg(not(target_arch = "wasm32"))]
    let result = {
        let _ = (canvas_id, game, seed);
        Err("the browser build only runs on wasm32".into())
    };
    result
}
