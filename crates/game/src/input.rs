//! Per-tick player input.

use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize};

/// Button bits for `PlayerInput::buttons`.
pub mod buttons {
    pub const ACTION: u16 = 1;
    pub const START: u16 = 2;
    pub const BACK: u16 = 4;
}

/// One player's input for one tick: a direction on each axis in `-1..=1` and a button bitset. When read, a missing
/// `axis` is `[0, 0]` and missing `buttons` are 0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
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

/// The input of up to four players for one tick. It is always written with all four players; when read, one to four
/// may be given and the rest are idle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Inputs {
    #[serde(deserialize_with = "one_to_four")]
    #[schemars(with = "Vec<PlayerInput>", length(min = 1, max = 4))]
    pub players: [PlayerInput; 4],
}

/// Reads one to four players, filling the rest with the idle input.
fn one_to_four<'de, D: Deserializer<'de>>(d: D) -> Result<[PlayerInput; 4], D::Error> {
    let given = Vec::<PlayerInput>::deserialize(d)?;
    if given.is_empty() || given.len() > 4 {
        let message = format!("{} players; there must be 1 to 4", given.len());
        return Err(serde::de::Error::custom(message));
    }
    let mut players = [PlayerInput::default(); 4];
    players[..given.len()].copy_from_slice(&given);
    Ok(players)
}

impl Inputs {
    /// The same inputs with every player's axes clamped to `-1..=1`.
    pub fn clamped(self) -> Inputs {
        Inputs {
            players: self.players.map(PlayerInput::clamped),
        }
    }
}
