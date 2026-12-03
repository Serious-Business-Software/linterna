//! Fixed-point types and backend interfaces for opt-in, headless physics.
#![forbid(unsafe_code)]

pub use fixed::{Fx, StateHash, Vec2Fx, WorldPos};
pub use world::{TileCoord, TileRect};

mod backend;
mod types;

pub use backend::*;
pub use types::*;
