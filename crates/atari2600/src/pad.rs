//! First-class Atari 2600 controller format ([`Atari2600Pad`]) and 60 Hz refresh input latch ([`Pad`]).
//!
//! [`Atari2600Pad`] gives games strongly-typed access to Player 1 and Player 2 CX40 joysticks
//! (`up`, `down`, `left`, `right`, `fire`) and front-panel console switches (`game_select`,
//! `game_reset`, `left_difficulty_a`, `right_difficulty_a`), roundtripping losslessly through
//! Linterna's deterministic [`Inputs`] using unused high bits (`7..=10`) of [`PlayerInput::buttons`](game::PlayerInput::buttons).

use crate::device::{Controls, keys};
use game::{Inputs, buttons};
use serde::{Deserialize, Serialize};

/// Console-specific button bits stored in unused high bits `7..=10` of `PlayerInput::buttons`.
pub mod console_buttons {
    /// Console `GAME SELECT` switch (`SWCHB` bit 1). Also mirrors `buttons::SECONDARY` on desktop.
    pub const GAME_SELECT: u16 = 1 << 7;
    /// Console `GAME RESET` switch (`SWCHB` bit 0). Also mirrors `buttons::START` on desktop.
    pub const GAME_RESET: u16 = 1 << 8;
    /// Console `LEFT DIFFICULTY` switch set to `A` / Expert (`SWCHB` bit 6).
    pub const LEFT_DIFFICULTY_A: u16 = 1 << 9;
    /// Console `RIGHT DIFFICULTY` switch set to `A` / Expert (`SWCHB` bit 7).
    pub const RIGHT_DIFFICULTY_A: u16 = 1 << 10;

    pub(crate) const ALL_MASK: u16 =
        GAME_SELECT | GAME_RESET | LEFT_DIFFICULTY_A | RIGHT_DIFFICULTY_A;
}

/// First-class Atari 2600 CX40 joystick and front-panel switch state for one player port
/// (`player = 0` for Left / Player 1, `player = 1` for Right / Player 2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Atari2600Pad {
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
    pub fire: bool,
    pub game_select: bool,
    pub game_reset: bool,
    pub left_difficulty_a: bool,
    pub right_difficulty_a: bool,
}

impl Atari2600Pad {
    /// Decodes `player`'s Atari 2600 joystick (`0` = Player 1, `1` = Player 2) and the console's
    /// front-panel switches from a recorded Linterna [`Inputs`] frame.
    pub fn of(inputs: &Inputs, player: usize) -> Atari2600Pad {
        let Some(p) = inputs.players.get(player) else {
            return Atari2600Pad::default();
        };
        // Console switches sit on the front panel of the Atari 2600, so switches encoded on
        // `player` itself or on `players[0]` (when driven by hardware) are visible to both ports.
        let panel = p.buttons | (inputs.players[0].buttons & console_buttons::ALL_MASK);
        Atari2600Pad {
            up: p.axis[1] > 0,
            down: p.axis[1] < 0,
            left: p.axis[0] < 0,
            right: p.axis[0] > 0,
            fire: (p.buttons & buttons::ACTION) != 0,
            game_select: (p.buttons & (console_buttons::GAME_SELECT | buttons::SECONDARY)) != 0
                || (inputs.players[0].buttons & console_buttons::GAME_SELECT) != 0,
            game_reset: (p.buttons & (console_buttons::GAME_RESET | buttons::START)) != 0
                || (inputs.players[0].buttons & console_buttons::GAME_RESET) != 0,
            left_difficulty_a: (panel & console_buttons::LEFT_DIFFICULTY_A) != 0,
            right_difficulty_a: (panel & console_buttons::RIGHT_DIFFICULTY_A) != 0,
        }
    }

    /// Encodes this joystick and console switch state into `inputs.players[player]` without
    /// disturbing unrelated players or non-Atari lifecycle flags (`BACKGROUNDED`, `RESUMED`).
    pub fn write_into(&self, player: usize, inputs: &mut Inputs) {
        let Some(dst) = inputs.players.get_mut(player) else {
            return;
        };
        dst.axis = [
            i8::from(self.right) - i8::from(self.left),
            i8::from(self.up) - i8::from(self.down),
        ];
        let clear_mask =
            buttons::ACTION | buttons::START | buttons::SECONDARY | console_buttons::ALL_MASK;
        let mut bits = dst.buttons & !clear_mask;
        if self.fire {
            bits |= buttons::ACTION;
        }
        if self.game_select {
            bits |= buttons::SECONDARY | console_buttons::GAME_SELECT;
        }
        if self.game_reset {
            bits |= buttons::START | console_buttons::GAME_RESET;
        }
        if self.left_difficulty_a {
            bits |= console_buttons::LEFT_DIFFICULTY_A;
        }
        if self.right_difficulty_a {
            bits |= console_buttons::RIGHT_DIFFICULTY_A;
        }
        dst.buttons = bits;
    }

    /// Signed `[x, y]` direction vector in `-1..=1` (`+x` right, `+y` up, matching `PlayerInput::axis`).
    pub const fn axis(&self) -> [i8; 2] {
        [
            (self.right as i8) - (self.left as i8),
            (self.up as i8) - (self.down as i8),
        ]
    }
}

/// Accumulates held and momentarily pressed Atari 2600 hardware controls across 60 Hz refreshes
/// until the next game tick consumes them as [`Inputs`] for both Player 1 and Player 2.
#[derive(Clone, Debug, Default)]
pub struct Pad {
    held: u16,
    pressed: u16,
}

impl Pad {
    pub fn read(&mut self, now: Controls) {
        self.held = now.held;
        self.pressed |= now.pressed;
    }

    pub fn read_bits(&mut self, held: u16) {
        let newly_pressed = held & !self.held;
        self.held = held;
        self.pressed |= newly_pressed;
    }

    pub fn take(&mut self) -> Inputs {
        let active = self.held | core::mem::take(&mut self.pressed);
        let is = |bit: u16| (active & bit) != 0;
        let mut inputs = Inputs::default();

        let p1 = Atari2600Pad {
            up: is(keys::UP),
            down: is(keys::DOWN),
            left: is(keys::LEFT),
            right: is(keys::RIGHT),
            fire: is(keys::FIRE),
            game_select: is(keys::SELECT),
            game_reset: is(keys::RESET),
            left_difficulty_a: is(keys::LEFT_DIFF_A),
            right_difficulty_a: is(keys::RIGHT_DIFF_A),
        };
        p1.write_into(0, &mut inputs);

        let p2 = Atari2600Pad {
            up: is(keys::P2_UP),
            down: is(keys::P2_DOWN),
            left: is(keys::P2_LEFT),
            right: is(keys::P2_RIGHT),
            fire: is(keys::P2_FIRE),
            game_select: is(keys::SELECT),
            game_reset: is(keys::RESET),
            left_difficulty_a: is(keys::LEFT_DIFF_A),
            right_difficulty_a: is(keys::RIGHT_DIFF_A),
        };
        p2.write_into(1, &mut inputs);

        inputs
    }

    pub fn let_go(&mut self) {
        *self = Pad::default();
    }
}
