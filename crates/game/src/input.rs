//! Per-tick player and mouse input, and the recorded UI action.

mod action;

use crate::prelude::*;
pub use action::{UiAction, UiDir, UiText, WidgetId};
use fixed::WorldPos;

use crate::crank::Crank;
use crate::face::Face;
use crate::motion::Motion;
use crate::{NetInputs, Signal, StateHasher};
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
    /// Left shoulder bumper (`L` on Super NES / 16-bit controllers and modern gamepads).
    pub const SHOULDER_L: u16 = 1 << 7;
    /// Right shoulder bumper (`R` on Super NES / 16-bit controllers and modern gamepads).
    pub const SHOULDER_R: u16 = 1 << 8;
    /// Set on player one for the last tick before the app goes to the background (F-154). Recorded like any
    /// button, so replays see it on the same tick.
    pub const BACKGROUNDED: u16 = 1 << 14;
    /// Set on player one for the first tick after the app returns to the foreground.
    pub const RESUMED: u16 = 1 << 15;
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

    /// The buttons down in this input that were up in `previous`, such as last tick's input.
    pub fn pressed_since(self, previous: PlayerInput) -> u16 {
        self.buttons & !previous.buttons
    }
}

/// Remembers every player's buttons from the last tick, so a game can ask what went down ("pressed this tick"),
/// came up or is held. Keep one in the game's state, call `update` once at the start of each tick, and save and hash
/// it with the rest of the state (`hash_into`), so replays and seeks see the same presses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ButtonEdges {
    previous: [u16; 4],
    current: [u16; 4],
}

impl ButtonEdges {
    /// Moves on to this tick's inputs.
    pub fn update(&mut self, inputs: &Inputs) {
        self.previous = self.current;
        self.current = inputs.players.map(|p| p.buttons);
    }

    /// Whether any of `button`'s bits went down for `player` this tick (false past the fourth player).
    pub fn pressed(&self, player: usize, button: u16) -> bool {
        self.pressed_bits(player) & button != 0
    }

    /// Every button that went down for `player` this tick.
    pub fn pressed_bits(&self, player: usize) -> u16 {
        let [previous, current] = self.of(player);
        current & !previous
    }

    /// Whether any of `button`'s bits came up for `player` this tick.
    pub fn released(&self, player: usize, button: u16) -> bool {
        let [previous, current] = self.of(player);
        previous & !current & button != 0
    }

    /// Whether any of `button`'s bits is down for `player` this tick.
    pub fn held(&self, player: usize, button: u16) -> bool {
        self.of(player)[1] & button != 0
    }

    pub fn hash_into(&self, h: &mut StateHasher) {
        for v in self.previous.into_iter().chain(self.current) {
            h.write_u32(u32::from(v));
        }
    }

    fn of(&self, player: usize) -> [u16; 2] {
        match (self.previous.get(player), self.current.get(player)) {
            (Some(p), Some(c)) => [*p, *c],
            _ => [0, 0],
        }
    }
}

/// One finger on the screen, for a game that takes fingers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Finger {
    /// Where it is, as [`Space::Screen`](crate::Space::Screen) measures it.
    pub pos: [i16; 2],
}

/// The input of up to four players for one tick, plus optional mouse input, aim, UI action, online fields,
/// signal, motion, fingers, face and crank.
/// Players are always written with all four slots; when read, one to four may be given and the rest are idle.
/// `mouse`, `ui`, `net`, `signal`, `motion`, `face` and `crank` are omitted when `None`, and `aim` and `fingers` when
/// empty.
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
    /// The UI action for this tick; omitted from JSON when None.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui: Option<UiAction>,
    /// Online play fields for this tick; `None` in every local session, and omitted from JSON when `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub net: Option<NetInputs>,
    /// At most one answer from a host service this tick; omitted from JSON when `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signal: Option<Signal>,
    /// How the phone is held and moved, for a game with [`Game::MOTION`](crate::Game::MOTION); `None` without a
    /// sensor or permission, and in online play. Omitted from JSON when `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion: Option<Motion>,
    /// Up to five fingers on the screen, each in the same place from landing to lifting. Always empty in online play;
    /// omitted from JSON when empty.
    #[serde(default, skip_serializing_if = "no_fingers")]
    pub fingers: [Option<Finger>; 5],
    /// Where the player looks, for a game with [`Game::FACE`](crate::Game::FACE); `None` without a face camera,
    /// permission or a face in view, and in online play. Omitted from JSON when `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face: Option<Face>,
    /// The crank, for a game with [`Game::CRANK`](crate::Game::CRANK); `None` where there is none, and in online play.
    /// Omitted from JSON when `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crank: Option<Crank>,
}

/// One recorded form per aim: `-32768` becomes `-32767` so both directions have the same range, and a centred
/// stick (`[0, 0]`) is recorded as no aim.
pub fn canonical_aim(aim: Option<[i16; 2]>) -> Option<[i16; 2]> {
    aim.map(|a| a.map(|v| v.max(-i16::MAX)))
        .filter(|a| *a != [0, 0])
}

fn no_aim(aim: &[Option<[i16; 2]>; 4]) -> bool {
    aim.iter().all(Option::is_none)
}

fn no_fingers(fingers: &[Option<Finger>; 5]) -> bool {
    fingers.iter().all(Option::is_none)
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
    /// The app going to the background or returning on this tick, from player one's lifecycle bits.
    pub fn lifecycle(&self) -> Option<crate::platform::Lifecycle> {
        use crate::platform::Lifecycle;
        let held = self.players[0].buttons;
        if held & buttons::BACKGROUNDED != 0 {
            Some(Lifecycle::Backgrounded)
        } else if held & buttons::RESUMED != 0 {
            Some(Lifecycle::Resumed)
        } else {
            None
        }
    }

    /// The recorded aim for a player slot, if present.
    pub fn aim(&self, player: usize) -> Option<[i16; 2]> {
        self.aim.get(player).copied().flatten()
    }

    /// Whether slot `slot` has a connected player. Always true for every slot in a local session (`net` is `None`).
    pub fn connected(&self, slot: usize) -> bool {
        match self.net {
            None => true,
            Some(net) => slot < 4 && (net.present & (1 << slot)) != 0,
        }
    }

    /// Slot `slot`'s pointer: `net.pointers[slot]` online; `mouse` for slot 0 and `None` for the others locally.
    pub fn pointer(&self, slot: usize) -> Option<MouseInput> {
        match self.net {
            Some(net) => net.pointers.get(slot).copied().flatten(),
            None if slot == 0 => self.mouse,
            None => None,
        }
    }

    /// The slot that issued `ui`: `net.ui_player` online, 0 locally.
    pub fn ui_player(&self) -> usize {
        match self.net {
            Some(net) => usize::from(net.ui_player),
            None => 0,
        }
    }

    /// Whether these are what a tick gets as they are: [`Inputs::clamped`] changes nothing, and there is no UI action
    /// to check.
    pub(crate) fn is_settled(&self) -> bool {
        let axes = self.players.iter().flat_map(|p| p.axis);
        self.mouse.is_none()
            && self.ui.is_none()
            && self.net.is_none()
            && self.crank.is_none()
            && self.aim.iter().all(Option::is_none)
            && axes.into_iter().all(|a| (-1..=1).contains(&a))
    }

    /// The same inputs with every player's axes clamped to `-1..=1`, any mouse position rebased, and any online
    /// `net` canonicalized (presence masked to four slots, `ui_player` zeroed when out of range or when `ui` is
    /// `None`, and each pointer rebased). `ui` is left alone; `Session::step` checks it against the tree.
    pub fn clamped(self) -> Inputs {
        Inputs {
            players: self.players.map(PlayerInput::clamped),
            mouse: self.mouse.map(MouseInput::clamped),
            aim: self.aim.map(canonical_aim),
            ui: self.ui,
            net: self.net.map(|net| NetInputs {
                present: net.present & 0b1111,
                ui_player: if self.ui.is_some() && net.ui_player < 4 {
                    net.ui_player
                } else {
                    0
                },
                pointers: net.pointers.map(|p| p.map(MouseInput::clamped)),
            }),
            signal: self.signal,
            motion: self.motion,
            fingers: self.fingers,
            face: self.face,
            crank: self.crank.map(Crank::canonical),
        }
    }
}
