//! How the player holds and moves a phone (phone input contract), as recorded input. A host fills
//! [`Inputs::motion`](crate::Inputs::motion) only for a game that sets [`Game::MOTION`](crate::Game::MOTION), and it
//! is `None` wherever there is no sensor, no permission or no player holding the device, so a game must be playable
//! without it.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// How the phone is held and moved, for one tick. Every vector is x to the right, y up and z out of the screen towards
/// the player, as the player sees the game, whichever way round the screen is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Motion {
    /// The way down, 64 to one g: `[0, -64, 0]` is upright, `[0, 0, -64]` is flat on a table facing up.
    pub down: [i8; 3],
    /// How far the phone turned since the last tick about each axis, in hundredths of a degree, right-handed. It is
    /// a sum of every reading, so aiming does not depend on the frame rate.
    pub turned: [i16; 3],
    /// How hard the phone is being moved, in any direction, without gravity, 16 to one g.
    pub push: u8,
}
