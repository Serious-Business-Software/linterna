//! Online play declaration and inputs carried on [`crate::Inputs`].

use crate::MouseInput;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// How a game takes part in online play. The default, `Netplay::OFF`, keeps hosts from offering it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Netplay {
    /// Fewest players in a match, 1..=4 when online play is on (`min_players <= max_players`). A match starts with
    /// at least `min_players` slots taken.
    min_players: u8,
    /// Most players in a match, 1..=4 when online play is on (0 when off).
    max_players: u8,
    /// Whether a new player may take a free slot in a running match (late join). Rejoining one's own slot after a
    /// drop is always allowed while the match runs.
    drop_in: bool,
    /// Whether spectators may watch.
    spectators: bool,
}

impl Netplay {
    /// Online play disabled (`max_players` is 0): hosts never offer online play.
    pub const OFF: Netplay = Netplay {
        min_players: 0,
        max_players: 0,
        drop_in: false,
        spectators: false,
    };

    /// Enables online play for `min..=max` players (bounds `1..=4`, `min <= max`), with `drop_in` false and
    /// `spectators` true. Panics when the bounds are violated.
    pub const fn players(min: u8, max: u8) -> Netplay {
        assert!(
            min >= 1,
            "Netplay::players requires min >= 1 (bounds 1..=4)"
        );
        assert!(
            max <= 4,
            "Netplay::players requires max <= 4 (bounds 1..=4)"
        );
        assert!(
            min <= max,
            "Netplay::players requires min <= max (bounds 1..=4)"
        );
        Netplay {
            min_players: min,
            max_players: max,
            drop_in: false,
            spectators: true,
        }
    }

    /// Sets whether a new player may take a free slot in a running match.
    pub const fn drop_in(self, on: bool) -> Netplay {
        Netplay {
            drop_in: on,
            ..self
        }
    }

    /// Sets whether spectators may watch.
    pub const fn spectators(self, on: bool) -> Netplay {
        Netplay {
            spectators: on,
            ..self
        }
    }

    /// Fewest players in a match (0 when online play is off).
    pub const fn min_players(self) -> u8 {
        self.min_players
    }

    /// Most players in a match (0 when online play is off).
    pub const fn max_players(self) -> u8 {
        self.max_players
    }

    /// Whether a new player may take a free slot in a running match.
    pub const fn allows_drop_in(self) -> bool {
        self.drop_in
    }

    /// Whether spectators may watch.
    pub const fn allows_spectators(self) -> bool {
        self.spectators
    }

    /// Whether online play is enabled (`max_players > 0`).
    pub const fn is_on(self) -> bool {
        self.max_players > 0
    }
}

/// What the engine adds to a tick's inputs in an online match. `None` in every local session, so every existing
/// replay, save and agent input reads and writes unchanged.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct NetInputs {
    /// Bit `s` set when slot `s` is taken by a connected player on this tick (rule 14).
    pub present: u8,
    /// The slot whose peer issued this tick's `Inputs::ui` (rule 9); 0 when there is none.
    pub ui_player: u8,
    /// Each slot's pointer, in the game's `mouse_space`, from that slot's peer (rule 9).
    #[serde(skip_serializing_if = "no_pointers")]
    pub pointers: [Option<MouseInput>; 4],
}

fn no_pointers(pointers: &[Option<MouseInput>; 4]) -> bool {
    pointers.iter().all(Option::is_none)
}
