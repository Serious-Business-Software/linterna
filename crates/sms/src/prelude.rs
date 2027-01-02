//! Ergonomic imports for `#![no_std]` Sega Master System games: `use sms::prelude::*;`.

pub use crate::pad::{ConsoleButtons, SmsPad, SmsPadEdges};
pub use crate::{Device, Pace, Pretend, Projector, Runner, StartError};
pub use fixed::{Angle, Fx, Rng, StateHash, Vec2Fx, WorldPos};
pub use game::draw::DrawIds;
pub use game::input::ButtonEdges;
pub use game::save::SaveGame;
pub use game::session::Session;
pub use game::text::{Align, DEFAULT_FONT, FontAsset, FontId};
pub use game::{
    Camera, Color, ConfigError, DrawItem, DrawList, EscapeKey, Event, FillShape, Game, HashState,
    Inputs, PlayerInput, Rgba, Screen, ScreenFit, Space, SpriteId, StateHasher, TickCtx, View,
    buttons,
};
