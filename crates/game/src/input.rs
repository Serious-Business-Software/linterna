//! Per-tick player and mouse input.

use fixed::WorldPos;
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize};

/// Button bits for `PlayerInput::buttons`.
pub mod buttons {
    pub const ACTION: u16 = 1;
    pub const START: u16 = 2;
    pub const BACK: u16 = 4;
    pub const SECONDARY: u16 = 8;
    pub const RUN: u16 = 16;
    pub const INTERACT: u16 = 32;
    pub const SLEEP: u16 = 64;
}

/// Button bits for `MouseInput::buttons`.
pub mod mouse_buttons {
    pub const LEFT: u8 = 1;
    pub const RIGHT: u8 = 2;
    pub const MIDDLE: u8 = 4;
}

/// Mouse state for one tick: canonical chunk/local position, button bitset, and wheel notch delta.
/// Live input uses [`crate::Game::mouse_space`], which defaults to world space.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct MouseInput {
    #[serde(with = "crate::serde_pos")]
    #[schemars(with = "crate::serde_pos::WorldPosSchema")]
    pub pos: WorldPos,
    pub buttons: u8,
    pub wheel: i16,
}

impl MouseInput {
    /// The same mouse input with `pos` rebased into canonical chunk and local coordinates.
    pub fn clamped(self) -> MouseInput {
        MouseInput {
            pos: self.pos.rebase(),
            buttons: self.buttons,
            wheel: self.wheel,
        }
    }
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

/// The input of up to four players for one tick, plus optional mouse input. Players are always written
/// with all four slots; when read, one to four may be given and the rest are idle. `mouse` is omitted when `None`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Inputs {
    #[serde(deserialize_with = "one_to_four")]
    #[schemars(with = "Vec<PlayerInput>", length(min = 1, max = 4))]
    pub players: [PlayerInput; 4],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mouse: Option<MouseInput>,
    /// Optional Q15-style aim per player, with positive components pointing right and up.
    #[serde(default, skip_serializing_if = "no_aim")]
    pub aim: [Option<[i16; 2]>; 4],
}

/// One recorded form per aim: `-32768` becomes `-32767` so both directions have the same range, and a centred
/// stick (`[0, 0]`) is recorded as no aim.
fn canonical_aim(aim: Option<[i16; 2]>) -> Option<[i16; 2]> {
    aim.map(|a| a.map(|v| v.max(-i16::MAX)))
        .filter(|a| *a != [0, 0])
}

fn no_aim(aim: &[Option<[i16; 2]>; 4]) -> bool {
    aim.iter().all(Option::is_none)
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
    /// The recorded aim for a player slot, if present.
    pub fn aim(&self, player: usize) -> Option<[i16; 2]> {
        self.aim.get(player).copied().flatten()
    }

    /// The same inputs with every player's axes clamped to `-1..=1` and any mouse position rebased.
    pub fn clamped(self) -> Inputs {
        Inputs {
            players: self.players.map(PlayerInput::clamped),
            mouse: self.mouse.map(MouseInput::clamped),
            aim: self.aim.map(canonical_aim),
        }
    }
}
