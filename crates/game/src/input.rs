//! Per-tick player input.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Button bits for `PlayerInput::buttons`.
pub mod buttons {
    pub const ACTION: u16 = 1;
    pub const START: u16 = 2;
    pub const BACK: u16 = 4;
}

/// One player's input for one tick: a direction on each axis in `-1..=1` and a button bitset.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PlayerInput {
    pub axis: [i8; 2],
    pub buttons: u16,
}

impl PlayerInput {
    /// The same input with each axis clamped to `-1..=1`.
    pub fn clamped(self) -> PlayerInput {
        PlayerInput {
            axis: self.axis.map(|a| a.clamp(-1, 1)),
            buttons: self.buttons,
        }
    }
}

/// The input of up to four players for one tick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Inputs {
    pub players: [PlayerInput; 4],
}

impl Inputs {
    /// The same inputs with every player's axes clamped to `-1..=1`.
    pub fn clamped(self) -> Inputs {
        Inputs {
            players: self.players.map(PlayerInput::clamped),
        }
    }
}
