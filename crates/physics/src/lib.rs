//! Fixed-point types and backend interfaces for opt-in, headless physics.
#![forbid(unsafe_code)]

pub use fixed::{Fx, StateHash, Vec2Fx, WorldPos};
pub use geom::Sidedness;
pub use world::{TileCoord, TileRect};

mod backend;
mod broad;
/// The convex cast kernel, moved to `geom`.
mod cast {
    pub use geom::{CAST_STEP_BUDGET, CastHit, cast};
}
mod character;
mod checkpoint;
/// The convex contact kernels, moved to `geom`.
mod collide {
    pub(crate) use geom::raw::{ContactPoint, contact_manifold, dot_raw};
    pub use geom::{Contact, Convex, contact};
}
mod commands;
mod config;
mod debug;
mod definitions;
mod filter;
pub mod fixture;
mod game_world;
pub mod keyed;
mod math;
mod place;
pub mod scripted;
mod sensors;
pub mod shapes;
mod solver;
pub mod split;
pub mod stream;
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
