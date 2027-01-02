//! One-line import for `#![no_std]` Super NES games: `use snes::prelude::*;`.
//!
//! Exports the same core Linterna game types as `linterna::prelude` alongside [`Runner`], [`SoundTable`], [`SpcPatch`],
//! and [`SpcWave`], so the same game source compiles for desktop windows and `.sfc` cartridges.

pub use crate::audio::{SoundTable, SpcCommand, SpcPatch, SpcWave};
pub use crate::device::{Device, Joypad, keys, snes_buttons};
pub use crate::pad::SnesPad;
pub use crate::ppu::{PpuFrame, Projector, SCREEN_HEIGHT, SCREEN_WIDTH};
pub use crate::render::render_rgba;
pub use crate::{Runner, StartError};
pub use fixed::{Angle, Fx, Rng, StateHash, Vec2Fx, WorldPos};
pub use game::draw::DrawIds;
pub use game::input::ButtonEdges;
pub use game::save::SaveGame;
pub use game::session::Session;
pub use game::text::{Align, DEFAULT_FONT, FontAsset, FontId};
pub use game::{
    Atlas, AtlasRect, AtlasSprite, Camera, Color, ConfigError, DrawItem, DrawList, Event,
    FillShape, Game, HashState, Inputs, PlayerInput, Rgba, Screen, Space, SpriteId, StateHasher,
    TextEffect, TickCtx, View, buttons,
};
