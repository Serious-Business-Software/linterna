//! What a game for a one-bit handheld needs, in one line: `use handheld::prelude::*;`. The names are the engine's own,
//! the same as in `linterna::prelude`, so the game is the same one on a computer. The rest is under
//! [`handheld::game`](crate::game) and [`handheld::fixed`](crate::fixed).

pub use crate::sound::Bank;
pub use crate::{Runner, StartError};
pub use fixed::{Angle, Fx, Rng, StateHash, Vec2Fx, WorldPos};
pub use game::crank::{Crank, Notches};
pub use game::draw::DrawIds;
pub use game::input::ButtonEdges;
pub use game::one_bit::{OneBit, Tone};
pub use game::save::SaveGame;
pub use game::session::Session;
pub use game::text::{Align, DEFAULT_FONT, FontAsset, FontId};
pub use game::{
    Camera, Color, ConfigError, DrawItem, DrawList, Event, Game, HashState, Inputs, PlayerInput,
    Rgba, Screen, Space, SpriteId, StateHasher, TickCtx, View, buttons,
};
