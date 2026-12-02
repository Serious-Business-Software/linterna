//! The lean game runtime: the windowed loop and its helpers, without the `linterna` tool.
#![forbid(unsafe_code)]

pub mod bindings;
pub mod clock;
pub mod game_keys;
pub mod gfx;
pub mod input_state;
pub mod keys;
pub mod stats;
pub mod view;
