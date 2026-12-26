//! Pictures of black and white pixels, for a game made for a display that has no greys. A game that sets
//! [`Game::ONE_BIT`](crate::Game::ONE_BIT) is drawn by the one-bit renderer on every host: exactly
//! [`Game::SCREEN`](crate::Game::SCREEN) pixels, one screen unit to a pixel. None of it is state.

mod page;

pub use page::BitPage;

/// How a game's colours become black and white.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OneBit {
    pub tone: Tone,
}

/// How a pixel's brightness, 0 to 255, becomes black or white. From 243 up it is always white and from 12 down always
/// black, so solid art has no stray pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// White when it is at least this bright. Something see-through draws whole from half its alpha up.
    Threshold(u8),
    /// Greys become a fixed 8 by 8 pattern of black and white pixels, which stays still on what it is drawn on.
    Pattern,
}

impl OneBit {
    /// Greys as patterns.
    pub const PATTERN: OneBit = OneBit {
        tone: Tone::Pattern,
    };
    /// Black or white, whichever is nearer.
    pub const THRESHOLD: OneBit = OneBit {
        tone: Tone::Threshold(128),
    };
}
