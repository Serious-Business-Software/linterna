//! Fixed-point types and backend interfaces for opt-in, headless physics.
#![forbid(unsafe_code)]

pub use fixed::{Fx, StateHash, Vec2Fx, WorldPos};
pub use world::{TileCoord, TileRect};

mod backend;
mod broad;
mod cast;
mod character;
mod checkpoint;
mod collide;
mod commands;
mod config;
mod debug;
mod definitions;
mod filter;
pub mod fixture;
mod game_world;
mod math;
mod place;
pub mod scripted;
mod sensors;
mod solver;
mod tiles;
pub mod topology;
pub mod trace;
mod types;

pub use backend::*;
pub use broad::*;
pub use cast::*;
pub use character::*;
pub use checkpoint::*;
pub use collide::*;
pub use commands::*;
pub use config::checked_rebase;
pub use debug::*;
pub use filter::*;
pub use game_world::*;
pub use math::*;
pub use place::*;
pub use sensors::*;
pub use solver::*;
pub use tiles::*;
pub use topology::*;
pub use types::*;
