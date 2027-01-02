//! Everything an Atari 2600 Linterna game needs in one line: `use atari2600::prelude::*;`.
//! Mirrors `linterna::prelude` and `handheld::prelude` so the same `#![no_std]` game runs in a
//! desktop window and on an Atari 2600 cartridge.

pub use crate::pad::{Atari2600Pad, console_buttons};
pub use crate::sound::{TiaPatch, TiaSynth};
pub use crate::tia::TiaFrame;
pub use crate::{Controls, Device, Runner, StartError, Switches, keys};
pub use fixed::{Angle, Fx, Rng, StateHash, Vec2Fx, WorldPos};
pub use game::draw::DrawIds;
pub use game::input::ButtonEdges;
pub use game::session::Session;
pub use game::text::{Align, DEFAULT_FONT, FontAsset, FontId};
pub use game::{
    Camera, Color, ConfigError, DrawItem, DrawList, Event, FillShape, Game, HashState, Inputs,
    PlayerInput, Rgba, Screen, Space, SpriteId, StateHasher, TickCtx, View, buttons,
};
