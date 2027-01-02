//! Authentic Mattel Intellivision Hand Controller decoding (`$01FF` Player 1, `$01FE` Player 2) and Linterna input mapping.
//!
//! Each hand controller has a 16-direction pressure Disc, 3 electrical side action button codes, and a 12-key
//! telephone-style keypad (`0..=9`, `Clear`, `Enter`) wired onto an 8-bit active-low AY-3-8914 I/O port.

use crate::pad::{DISC_AIM_Q15, encode_keypad_bits};
use game::input::canonical_aim;
use game::{Inputs, PlayerInput, buttons};

/// One of the 16 clockwise directions of the Intellivision Hand Controller Disc (`0` = North, `4` = East, `8` = South, `12` = West).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum DiscDir {
    N = 0,
    NNE = 1,
    NE = 2,
    ENE = 3,
    E = 4,
    ESE = 5,
    SE = 6,
    SSE = 7,
    S = 8,
    SSW = 9,
    SW = 10,
    WSW = 11,
    W = 12,
    WNW = 13,
    NW = 14,
    NNW = 15,
}

/// Authentic Mattel 5-bit active-high switch codes (`bits 0..=4`) for each of the 16 Disc directions.
const DISC_MASKS: [u8; 16] = [
    0x04, // N
    0x14, // NNE
    0x16, // NE
    0x06, // ENE
    0x02, // E
    0x12, // ESE
    0x13, // SE
    0x03, // SSE
    0x01, // S
    0x11, // SSW
    0x19, // SW
    0x09, // WSW
    0x08, // W
    0x18, // WNW
    0x1C, // NW
    0x0C, // NNW
];

impl DiscDir {
    /// Authentic 5-bit active-high switch mask (`0x01..=0x1F`) for this direction.
    pub const fn active_mask(self) -> u8 {
        DISC_MASKS[self as usize]
    }

    /// Decodes a 5-bit active-high disc mask (`0x01..=0x1F`), or `None` when released or unmapped.
    pub const fn from_active_mask(mask: u8) -> Option<DiscDir> {
        match mask & 0x1F {
            0x04 => Some(DiscDir::N),
            0x14 => Some(DiscDir::NNE),
            0x16 => Some(DiscDir::NE),
            0x06 => Some(DiscDir::ENE),
            0x02 => Some(DiscDir::E),
            0x12 => Some(DiscDir::ESE),
            0x13 => Some(DiscDir::SE),
            0x03 => Some(DiscDir::SSE),
            0x01 => Some(DiscDir::S),
            0x11 => Some(DiscDir::SSW),
            0x19 => Some(DiscDir::SW),
            0x09 => Some(DiscDir::WSW),
            0x08 => Some(DiscDir::W),
            0x18 => Some(DiscDir::WNW),
            0x1C => Some(DiscDir::NW),
            0x0C => Some(DiscDir::NNW),
            _ => None,
        }
    }

    /// Projects the 16-direction Disc onto Linterna's `[-1..=1, -1..=1]` player axis (`+x` East, `+y` North).
    pub const fn axis(self) -> [i8; 2] {
        match self {
            DiscDir::N => [0, 1],
            DiscDir::NNE | DiscDir::NE | DiscDir::ENE => [1, 1],
            DiscDir::E => [1, 0],
            DiscDir::ESE | DiscDir::SE | DiscDir::SSE => [1, -1],
            DiscDir::S => [0, -1],
            DiscDir::SSW | DiscDir::SW | DiscDir::WSW => [-1, -1],
            DiscDir::W => [-1, 0],
            DiscDir::WNW | DiscDir::NW | DiscDir::NNW => [-1, 1],
        }
    }
}

/// Bitflags for the three electrical side action button signals of the Intellivision Hand Controller.
pub struct ActionButtons;

impl ActionButtons {
    /// Upper-left / upper-right top fire buttons (`0xA0` active mask -> `buttons::ACTION`).
    pub const TOP: u8 = 1;
    /// Lower-left side button (`0x60` active mask -> `buttons::SECONDARY`).
    pub const BOTTOM_LEFT: u8 = 2;
    /// Lower-right side button (`0xC0` active mask -> `buttons::RUN`).
    pub const BOTTOM_RIGHT: u8 = 4;
}

/// One of the 12 telephone-style keypad keys on the Intellivision Hand Controller.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KeypadKey {
    /// Numeric key `0..=9`.
    Digit(u8),
    /// Bottom-left `Clear` key (`0x41` active mask -> `buttons::BACK`).
    Clear,
    /// Bottom-right `Enter` key (`0x81` active mask -> `buttons::START`).
    Enter,
}

impl KeypadKey {
    /// Authentic 8-bit active-high switch matrix code (`1` bit in `0xE0` column + `1` bit in `0x0F` row).
    pub const fn active_mask(self) -> u8 {
        match self {
            KeypadKey::Digit(1) => 0x48,
            KeypadKey::Digit(2) => 0x28,
            KeypadKey::Digit(3) => 0x88,
            KeypadKey::Digit(4) => 0x44,
            KeypadKey::Digit(5) => 0x24,
            KeypadKey::Digit(6) => 0x84,
            KeypadKey::Digit(7) => 0x42,
            KeypadKey::Digit(8) => 0x22,
            KeypadKey::Digit(9) => 0x82,
            KeypadKey::Clear => 0x41,
            KeypadKey::Digit(0) => 0x21,
            KeypadKey::Enter => 0x81,
            KeypadKey::Digit(_) => 0x00,
        }
    }

    /// Decodes an 8-bit active-high keypad matrix code, or `None` when not a single valid keypad key.
    pub const fn from_active_mask(mask: u8) -> Option<KeypadKey> {
        match mask {
            0x48 => Some(KeypadKey::Digit(1)),
            0x28 => Some(KeypadKey::Digit(2)),
            0x88 => Some(KeypadKey::Digit(3)),
            0x44 => Some(KeypadKey::Digit(4)),
            0x24 => Some(KeypadKey::Digit(5)),
            0x84 => Some(KeypadKey::Digit(6)),
            0x42 => Some(KeypadKey::Digit(7)),
            0x22 => Some(KeypadKey::Digit(8)),
            0x82 => Some(KeypadKey::Digit(9)),
            0x41 => Some(KeypadKey::Clear),
            0x21 => Some(KeypadKey::Digit(0)),
            0x81 => Some(KeypadKey::Enter),
            _ => None,
        }
    }
}

/// Decoded state of one Mattel Intellivision Hand Controller.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Controller {
    pub disc: Option<DiscDir>,
    /// Bitmask of [`ActionButtons`].
    pub actions: u8,
    pub keypad: Option<KeypadKey>,
}

impl Controller {
    /// Encodes this controller state into an active-high switch mask (`0x00` when idle).
    /// When `keypad` is pressed without `disc` or `actions`, the keypad matrix code is emitted;
    /// otherwise `disc` (`bits 0..=4`) and `actions` (`bits 5..=7`) combine cleanly without conflict.
    pub const fn encode_active(self) -> u8 {
        if self.disc.is_none()
            && self.actions == 0
            && let Some(key) = self.keypad
        {
            return key.active_mask();
        }
        let disc_bits = match self.disc {
            Some(dir) => dir.active_mask(),
            None => 0,
        };
        let action_bits = if self.actions & ActionButtons::TOP != 0 {
            0xA0
        } else if self.actions & ActionButtons::BOTTOM_LEFT != 0 {
            0x60
        } else if self.actions & ActionButtons::BOTTOM_RIGHT != 0 {
            0xC0
        } else {
            0x00
        };
        disc_bits | action_bits
    }

    /// Encodes this controller state as the authentic active-low byte read from `$01FF` / `$01FE` (`0xFF` when idle).
    pub const fn encode_port(self) -> u8 {
        !self.encode_active()
    }

    /// Decodes an active-high switch byte (`!port_byte`).
    pub const fn decode_active(active: u8) -> Controller {
        if active == 0 {
            return Controller {
                disc: None,
                actions: 0,
                keypad: None,
            };
        }
        let top = active & 0xE0;
        let top_ones = top.count_ones();
        // Keypad presses assert exactly 1 column bit in 0xE0, bit 4 (0x10) == 0, and 1 row bit in 0x0F.
        if top_ones == 1
            && (active & 0x10) == 0
            && let Some(key) = KeypadKey::from_active_mask(active)
        {
            return Controller {
                disc: None,
                actions: 0,
                keypad: Some(key),
            };
        }
        // Side action buttons assert 2 bits (or all 3 if multiple pressed) in 0xE0.
        let actions = match top {
            0xA0 => ActionButtons::TOP,
            0x60 => ActionButtons::BOTTOM_LEFT,
            0xC0 => ActionButtons::BOTTOM_RIGHT,
            0xE0 => ActionButtons::TOP | ActionButtons::BOTTOM_LEFT,
            _ => 0,
        };
        let disc = DiscDir::from_active_mask(active & 0x1F);
        Controller {
            disc,
            actions,
            keypad: None,
        }
    }

    /// Decodes an active-low hardware port byte read from AY-3-8914 `$01FF` or `$01FE`.
    pub const fn decode_port(raw_port: u8) -> Controller {
        Self::decode_active(!raw_port)
    }

    /// Maps this controller's buttons and keypad onto Linterna's `buttons::*` bitmask (including bits `9..=12` keypad).
    pub const fn linterna_buttons(self) -> u16 {
        let mut mask = 0u16;
        if self.actions & ActionButtons::TOP != 0 {
            mask |= buttons::ACTION;
        }
        if self.actions & ActionButtons::BOTTOM_LEFT != 0 {
            mask |= buttons::SECONDARY;
        }
        if self.actions & ActionButtons::BOTTOM_RIGHT != 0 {
            mask |= buttons::RUN;
        }
        if let Some(key) = self.keypad {
            mask |= encode_keypad_bits(key);
            match key {
                KeypadKey::Enter => mask |= buttons::START,
                KeypadKey::Clear => mask |= buttons::BACK,
                _ => {}
            }
        }
        mask
    }

    /// Converts this controller snapshot directly to a [`PlayerInput`].
    pub fn to_player_input(self) -> PlayerInput {
        let axis = self.disc.map_or([0, 0], DiscDir::axis);
        PlayerInput {
            axis,
            buttons: self.linterna_buttons(),
        }
    }
}

/// Accumulates two Intellivision Hand Controllers across 60 Hz VBlanks and produces latched [`Inputs`] per game tick.
#[derive(Clone, Debug, Default)]
pub struct ControllerPad {
    latest: [Controller; 2],
    latched_buttons: [u16; 2],
    latched_disc: [Option<DiscDir>; 2],
    latched_keypad: [Option<KeypadKey>; 2],
}

impl ControllerPad {
    /// Samples both hand controllers (`players[0]` = Left `$01FF`, `players[1]` = Right `$01FE`).
    pub fn sample(&mut self, controllers: [Controller; 2]) {
        self.latest = controllers;
        for (i, &ctrl) in controllers.iter().enumerate() {
            // Keep non-keypad action/start/back bits OR-latched, and update 4-bit keypad slot to latest pressed key.
            let btns = ctrl.linterna_buttons();
            let non_kp = btns & !crate::pad::KEYPAD_BUTTON_MASK;
            let kp = btns & crate::pad::KEYPAD_BUTTON_MASK;
            self.latched_buttons[i] = (self.latched_buttons[i] | non_kp)
                | if kp != 0 {
                    kp
                } else {
                    self.latched_buttons[i] & crate::pad::KEYPAD_BUTTON_MASK
                };
            if ctrl.disc.is_some() {
                self.latched_disc[i] = ctrl.disc;
            }
            if ctrl.keypad.is_some() {
                self.latched_keypad[i] = ctrl.keypad;
            }
        }
    }

    /// Samples raw active-low port bytes `[$01FF, $01FE]`.
    pub fn sample_ports(&mut self, p1_port: u8, p2_port: u8) {
        self.sample([
            Controller::decode_port(p1_port),
            Controller::decode_port(p2_port),
        ]);
    }

    /// Latest decoded states of both hand controllers.
    pub const fn latest(&self) -> &[Controller; 2] {
        &self.latest
    }

    /// Latest keypad key pressed since the previous [`ControllerPad::take`] on controller `player` (`0` or `1`).
    pub const fn latched_keypad(&self, player: usize) -> Option<KeypadKey> {
        if player < 2 {
            self.latched_keypad[player]
        } else {
            None
        }
    }

    /// Consumes latched button edges for one game tick while keeping any currently held buttons/disc active.
    pub fn take(&mut self) -> Inputs {
        let mut inputs = Inputs::default();
        for i in 0..2 {
            let current = self.latest[i];
            let active_disc = current.disc.or(self.latched_disc[i]);
            let axis = active_disc.map_or([0, 0], DiscDir::axis);
            inputs.aim[i] = active_disc.and_then(|d| canonical_aim(Some(DISC_AIM_Q15[d as usize])));

            let cur_btns = current.linterna_buttons();
            let cur_kp = cur_btns & crate::pad::KEYPAD_BUTTON_MASK;
            let lat_kp = self.latched_buttons[i] & crate::pad::KEYPAD_BUTTON_MASK;
            let kp = if cur_kp != 0 { cur_kp } else { lat_kp };
            let non_kp = (cur_btns | self.latched_buttons[i]) & !crate::pad::KEYPAD_BUTTON_MASK;
            inputs.players[i] = PlayerInput {
                axis,
                buttons: non_kp | kp,
            };
            self.latched_buttons[i] = 0;
            self.latched_disc[i] = None;
            self.latched_keypad[i] = current.keypad;
        }
        inputs
    }

    /// Clears all held and latched controller state.
    pub fn reset(&mut self) {
        *self = ControllerPad::default();
    }
}
