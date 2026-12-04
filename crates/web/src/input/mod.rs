//! Device translation shared by the browser host: winit window events, Gamepad API snapshots, and
//! best-effort rumble.

mod pad;
mod window;

#[cfg(target_arch = "wasm32")]
mod web;

pub use pad::*;
pub use window::*;

#[cfg(target_arch = "wasm32")]
pub use web::*;
