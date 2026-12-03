//! Fixed-point types and backend interfaces for opt-in, headless physics.
#![forbid(unsafe_code)]

pub use fixed::{Fx, StateHash, Vec2Fx, WorldPos};
pub use world::{TileCoord, TileRect};

mod backend;
mod config;
mod types;

pub use backend::*;
pub use config::checked_rebase;
pub use types::*;
