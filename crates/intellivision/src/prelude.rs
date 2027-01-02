//! Everything a `#![no_std]` Mattel Intellivision game needs in one import: `use intellivision::prelude::*;`.

pub use crate::controller::{ActionButtons, Controller, ControllerPad, DiscDir, KeypadKey};
pub use crate::device::Device;
pub use crate::pad::IntellivisionPad;
pub use crate::palette::SticColor;
pub use crate::psg::SoundCue;
pub use crate::stic::{HardwareFrameWords, Mob, PsgState, SticFrame, SticMode};
pub use crate::{Runner, StartError};
pub use fixed::{Angle, Fx, Rng, StateHash, Vec2Fx, WorldPos};
pub use game::draw::{DrawIds, FillShape};
pub use game::input::ButtonEdges;
pub use game::session::Session;
pub use game::text::{Align, DEFAULT_FONT, FontAsset, FontId};
pub use game::{
    Camera, Color, ConfigError, DrawItem, DrawList, Event, Game, HashState, Inputs, PlayerInput,
    Rgba, Screen, Space, SpriteId, StateHasher, TickCtx, View, buttons,
};
