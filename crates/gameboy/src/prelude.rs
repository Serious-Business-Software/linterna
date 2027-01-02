//! Everything a `#![no_std]` Game Boy game crate needs in one import: `use gameboy::prelude::*;`.

pub use crate::{
    Buttons, CartridgeRunner, GameboyPad, PaletteKind, PpuState, Runner, SCREEN_HEIGHT,
    SCREEN_WIDTH, Shade, StartError, keys,
};
pub use fixed::{Angle, Fx, Rng, StateHash, Vec2Fx, WorldPos};
pub use game::draw::DrawIds;
pub use game::input::ButtonEdges;
pub use game::save::SaveGame;
pub use game::session::Session;
pub use game::text::{Align, DEFAULT_FONT, FontAsset, FontId};
pub use game::{
    Camera, Color, ConfigError, DrawItem, DrawList, Event, FillShape, Game, HashState, Inputs,
    PlayerInput, Rgba, Screen, Space, SpriteId, StateHasher, TickCtx, View, buttons,
};
