//! Fixed-point types and backend interfaces for opt-in, headless physics.
#![forbid(unsafe_code)]

pub use fixed::{Fx, StateHash, Vec2Fx, WorldPos};
pub use world::{TileCoord, TileRect};

mod backend;
mod checkpoint;
mod commands;
mod config;
mod definitions;
pub mod scripted;
pub mod topology;
pub mod trace;
mod types;

pub use backend::*;
pub use checkpoint::*;
pub use commands::*;
pub use config::checked_rebase;
pub use topology::*;
pub use types::*;
