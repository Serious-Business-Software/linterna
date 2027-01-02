//! Typed 12-button Super NES / Super Famicom controller (`SnesPad`) and two-player joypad accumulator (`Pad`).

use crate::device::{Joypad, keys, snes_buttons};
use game::{Inputs, PlayerInput, buttons};
use serde::{Deserialize, Serialize};

/// First-class 12-button Super NES / Super Famicom controller view over [`Inputs`].
///
/// Works identically across real SNES `$4218/$4219` hardware joypads, desktop/browser USB & Bluetooth gamepads
/// (`South`/`West`/`East`/`North`/`LeftBumper`/`RightBumper`/`Start`/`Select`), and desktop keyboards
/// (`WASD` + `J`/`E`/`Shift`/`U`/`O`/`Space`/`Backspace`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnesPad {
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
    pub b: bool,
    pub a: bool,
    pub y: bool,
    pub x: bool,
    pub l: bool,
    pub r: bool,
    pub select: bool,
    pub start: bool,
}

impl SnesPad {
    /// Reads `player` (`0` for Controller 1, `1` for Controller 2) from a tick's [`Inputs`].
    pub fn of(inputs: &Inputs, player: usize) -> SnesPad {
        inputs
            .players
            .get(player)
            .copied()
            .map(SnesPad::from_player)
            .unwrap_or_default()
    }

    /// Converts one [`PlayerInput`] into a typed 12-button [`SnesPad`].
    pub const fn from_player(p: PlayerInput) -> SnesPad {
        let b = p.buttons;
        SnesPad {
            left: p.axis[0] < 0,
            right: p.axis[0] > 0,
            up: p.axis[1] > 0,
            down: p.axis[1] < 0,
            a: (b & buttons::ACTION) != 0,
            b: (b & buttons::SECONDARY) != 0,
            x: (b & buttons::INTERACT) != 0,
            y: (b & buttons::RUN) != 0,
            l: (b & (snes_buttons::L | buttons::SLEEP)) != 0,
            r: (b & snes_buttons::R) != 0,
            select: (b & buttons::BACK) != 0,
            start: (b & buttons::START) != 0,
        }
    }

    /// Encodes this [`SnesPad`] into a Linterna [`PlayerInput`].
    pub const fn to_player_input(self) -> PlayerInput {
        let ax = (self.right as i8) - (self.left as i8);
        let ay = (self.up as i8) - (self.down as i8);
        let mut btns = 0u16;
        if self.a {
            btns |= buttons::ACTION;
        }
        if self.b {
            btns |= buttons::SECONDARY;
        }
        if self.x {
            btns |= buttons::INTERACT;
        }
        if self.y {
            btns |= buttons::RUN;
        }
        if self.l {
            btns |= snes_buttons::L;
        }
        if self.r {
            btns |= snes_buttons::R;
        }
        if self.select {
            btns |= buttons::BACK;
        }
        if self.start {
            btns |= buttons::START;
        }
        PlayerInput {
            axis: [ax, ay],
            buttons: btns,
        }
    }

    /// Writes this [`SnesPad`] into `inputs.players[player]` (no-op if `player >= 4`).
    pub fn write_into(self, inputs: &mut Inputs, player: usize) {
        if let Some(slot) = inputs.players.get_mut(player) {
            *slot = self.to_player_input();
        }
    }

    /// Decodes a raw 16-bit SNES `$4218/$4219` Auto-Joypad hardware register word.
    pub const fn from_hardware_bits(raw: u16) -> SnesPad {
        if (raw & 0x000F) != 0 {
            return SnesPad {
                up: false,
                down: false,
                left: false,
                right: false,
                b: false,
                a: false,
                y: false,
                x: false,
                l: false,
                r: false,
                select: false,
                start: false,
            };
        }
        SnesPad {
            b: (raw & keys::B) != 0,
            y: (raw & keys::Y) != 0,
            select: (raw & keys::SELECT) != 0,
            start: (raw & keys::START) != 0,
            up: (raw & keys::UP) != 0,
            down: (raw & keys::DOWN) != 0,
            left: (raw & keys::LEFT) != 0,
            right: (raw & keys::RIGHT) != 0,
            a: (raw & keys::A) != 0,
            x: (raw & keys::X) != 0,
            l: (raw & keys::L) != 0,
            r: (raw & keys::R) != 0,
        }
    }

    /// Encodes this [`SnesPad`] into a raw 16-bit SNES `$4218/$4219` Auto-Joypad hardware word.
    pub const fn to_hardware_bits(self) -> u16 {
        let mut w = 0u16;
        if self.b {
            w |= keys::B;
        }
        if self.y {
            w |= keys::Y;
        }
        if self.select {
            w |= keys::SELECT;
        }
        if self.start {
            w |= keys::START;
        }
        if self.up {
            w |= keys::UP;
        }
        if self.down {
            w |= keys::DOWN;
        }
        if self.left {
            w |= keys::LEFT;
        }
        if self.right {
            w |= keys::RIGHT;
        }
        if self.a {
            w |= keys::A;
        }
        if self.x {
            w |= keys::X;
        }
        if self.l {
            w |= keys::L;
        }
        if self.r {
            w |= keys::R;
        }
        w
    }

    /// Signed `[x, y]` D-pad direction in `-1..=1` (`+x` right, `+y` up).
    pub const fn dpad_axis(self) -> [i8; 2] {
        [
            (self.right as i8) - (self.left as i8),
            (self.up as i8) - (self.down as i8),
        ]
    }

    /// Returns a [`SnesPad`] with `true` only for buttons newly pressed on this tick compared to `previous`.
    pub const fn pressed_since(self, previous: SnesPad) -> SnesPad {
        SnesPad {
            up: self.up && !previous.up,
            down: self.down && !previous.down,
            left: self.left && !previous.left,
            right: self.right && !previous.right,
            b: self.b && !previous.b,
            a: self.a && !previous.a,
            y: self.y && !previous.y,
            x: self.x && !previous.x,
            l: self.l && !previous.l,
            r: self.r && !previous.r,
            select: self.select && !previous.select,
            start: self.start && !previous.start,
        }
    }
}

/// Accumulates SNES joypad state across 60 Hz refreshes and produces per-tick [`Inputs`].
#[derive(Clone, Debug, Default)]
pub struct Pad {
    held: [u16; 2],
    pressed: [u16; 2],
    prev_raw: [u16; 2],
}

impl Pad {
    /// Reads structured `[Joypad; 2]` from a [`Device`](crate::Device), latching any short button taps until [`Pad::take`].
    pub fn read(&mut self, pads: [Joypad; 2]) {
        for (i, pad) in pads.iter().enumerate() {
            let h = pad.held & keys::BUTTON_MASK;
            let p = pad.pressed & keys::BUTTON_MASK;
            self.held[i] = h;
            self.pressed[i] |= p;
            self.prev_raw[i] = h;
        }
    }

    /// Reads raw `$4218/$4219` and `$421A/$421B` 16-bit auto-joypad words directly from SNES hardware.
    pub fn read_raw(&mut self, raw: [u16; 2]) {
        const DPAD_MASK: u16 = keys::UP | keys::DOWN | keys::LEFT | keys::RIGHT;
        for (i, &word) in raw.iter().enumerate() {
            let h = word & keys::BUTTON_MASK;
            let valid = (word & 0x000F) == 0;
            let masked = if valid { h } else { 0 };
            let rising = (masked & !self.prev_raw[i]) & !DPAD_MASK;
            self.held[i] = masked;
            self.pressed[i] |= rising;
            self.prev_raw[i] = masked;
        }
    }

    /// Produces the [`Inputs`] for the next simulation tick, consuming latched short presses.
    pub fn take(&mut self) -> Inputs {
        let mut inputs = Inputs::default();
        self.take_into(&mut inputs);
        inputs
    }

    /// Like [`Pad::take`], for inputs that have nothing but what this wrote for the tick before.
    pub(crate) fn take_into(&mut self, inputs: &mut Inputs) {
        for i in 0..2 {
            let active = self.held[i] | core::mem::take(&mut self.pressed[i]);
            inputs.players[i] = SnesPad::from_hardware_bits(active).to_player_input();
        }
    }

    /// Clears all held and latched button state.
    pub fn let_go(&mut self) {
        *self = Pad::default();
    }
}
