//! Linterna in one dependency.
//!
//! A game implements [`Game`](prelude::Game): a config, a state, and `init`, `tick`, `hash`, `draw` and
//! `view`. All state arithmetic uses fixed-point numbers ([`Fx`](prelude::Fx)) and all randomness comes
//! from [`TickCtx::rand`](prelude::TickCtx::rand), so the same config, seed and inputs always replay
//! the same way. [`run`] opens a window and plays it.
//!
//! The engine crates are re-exported whole for anything the prelude leaves out: [`fixed`], [`game`],
//! [`world`] (tile maps, paths, line of sight), [`physics`], [`scene`] (node trees and prefabs),
//! [`locale`] (string tables and plurals), and with the `window` feature [`runtime`].

#![forbid(unsafe_code)]

pub use fixed;
pub use game;
pub use locale;
pub use physics;
pub use scene;
pub use schemars;
pub use serde;
pub use world;

#[cfg(feature = "audio")]
pub use audio;
#[cfg(feature = "window")]
pub use runtime;

/// The names nearly every game uses.
pub mod prelude {
    pub use fixed::{Angle, Fx, StateHash, Vec2Fx, WorldPos};
    pub use game::session::Session;
    pub use game::{
        Camera, Color, ConfigError, DrawItem, DrawList, Event, Game, Inputs, PlayerInput, Space,
        StateHasher, TickCtx, View, buttons,
    };

    #[cfg(feature = "window")]
    pub use crate::run;
}

/// Starts `G` from `config` and `seed` and plays it in a window until Escape or the window closes.
/// The session keeps one snapshot a second of game time, so it can seek back like any other.
#[cfg(feature = "window")]
pub fn run<G: game::Game>(config: G::Config, seed: u32) -> anyhow::Result<()> {
    let session = game::session::Session::<G>::new(config, seed, G::TICK_RATE.max(1))?;
    runtime::game_runner::play(session, None)
}
