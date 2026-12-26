//! What a game asks for in how it is drawn: how much 3D detail, and how many frames a second on a phone. It is read
//! from the state, like the volume, and nothing about how a frame was drawn ever comes back.

use crate::render::Detail;

/// Who decides the level of 3D detail.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DetailChoice {
    /// The engine: `Full`, and less while a phone is hot or saving power.
    #[default]
    Auto,
    /// The engine, but never better than this: a player's own graphics setting.
    AtMost(Detail),
    /// The game. A phone that gets hot is then slowed down by its system instead.
    Always(Detail),
}

impl DetailChoice {
    /// The level to draw when the engine would draw `limit`.
    pub fn level(self, limit: Detail) -> Detail {
        match self {
            DetailChoice::Auto => limit,
            DetailChoice::AtMost(best) => best.max(limit),
            DetailChoice::Always(level) => level,
        }
    }
}

/// How many frames a second to draw on a phone or tablet. Ticks keep the game's own rate; the frames between them
/// are interpolated. A computer or a browser always draws at its screen's rate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FrameRate {
    /// 60, the default: 120 nearly doubles the GPU's work, which costs battery and heats the phone.
    #[default]
    Standard,
    /// As many as the screen shows, up to 120, while the phone is cool. An iPhone also needs
    /// `frame-rate = "fastest"` under `[package.metadata.linterna]` in the package's manifest.
    Fastest,
}

/// How a game wants to be drawn at this point ([`crate::Game::drawing`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Drawing {
    pub detail: DetailChoice,
    pub frame_rate: FrameRate,
}
