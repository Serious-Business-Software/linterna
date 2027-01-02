//! Latches Game Boy joypad readings across VBlanks and converts them into [`game::Inputs`].

use crate::device::{Buttons, keys};
use game::{Inputs, buttons};

/// Gathers button holds and transient presses until the next simulation tick consumes them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pad {
    held: u8,
    pressed: u8,
}

impl Pad {
    /// Records the latest button state sampled by the hardware or test harness.
    pub fn read(&mut self, now: Buttons) {
        self.held = now.held;
        self.pressed |= now.pressed;
    }

    /// Produces [`Inputs`] for the next simulation tick, consuming transient `pressed` bits.
    pub fn take(&mut self) -> Inputs {
        let active = self.held | core::mem::take(&mut self.pressed);
        let is_down = |mask: u8| (active & mask) != 0;
        let axis_val = |pos: u8, neg: u8| i8::from(is_down(pos)) - i8::from(is_down(neg));

        let mut inputs = Inputs::default();
        inputs.players[0].axis = [
            axis_val(keys::RIGHT, keys::LEFT),
            axis_val(keys::UP, keys::DOWN),
        ];
        for (gb_key, game_btn) in [
            (keys::A, buttons::ACTION),
            (keys::B, buttons::SECONDARY),
            (keys::START, buttons::START),
            (keys::SELECT, buttons::BACK),
        ] {
            if is_down(gb_key) {
                inputs.players[0].buttons |= game_btn;
            }
        }
        inputs
    }

    /// Clears all held and latched button bits, such as across suspend or reset.
    pub fn let_go(&mut self) {
        *self = Pad::default();
    }
}

/// First-class typed representation of the physical 8-button Game Boy controller
/// (`D-pad`, `A`, `B`, `Select`, `Start`), readable from [`Inputs`] on every host
/// (desktop window, headless `Session`, replays, MCP agents, and exported `.gb` hardware).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GameboyPad {
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
    pub a: bool,
    pub b: bool,
    pub select: bool,
    pub start: bool,
}

impl GameboyPad {
    /// Decodes player one's Game Boy controller state from a tick's [`Inputs`].
    pub const fn of(inputs: &Inputs) -> GameboyPad {
        Self::player(inputs, 0)
    }

    /// Decodes `player`'s Game Boy controller state (`0..4`) from [`Inputs`].
    pub const fn player(inputs: &Inputs, player: usize) -> GameboyPad {
        if player >= 4 {
            return GameboyPad {
                up: false,
                down: false,
                left: false,
                right: false,
                a: false,
                b: false,
                select: false,
                start: false,
            };
        }
        let p = inputs.players[player];
        GameboyPad {
            right: p.axis[0] > 0,
            left: p.axis[0] < 0,
            up: p.axis[1] > 0,
            down: p.axis[1] < 0,
            a: (p.buttons & buttons::ACTION) != 0,
            b: (p.buttons & buttons::SECONDARY) != 0,
            select: (p.buttons & buttons::SELECT) != 0,
            start: (p.buttons & buttons::START) != 0,
        }
    }

    /// Signed `[dx, dy]` directional axis in `-1..=1` (`+x` right, `+y` up).
    pub const fn axis(self) -> [i8; 2] {
        [
            (self.right as i8) - (self.left as i8),
            (self.up as i8) - (self.down as i8),
        ]
    }

    /// Encodes this Game Boy pad state into `inputs.players[player]`.
    pub fn write_into(self, player: usize, inputs: &mut Inputs) {
        let Some(slot) = inputs.players.get_mut(player) else {
            return;
        };
        slot.axis = self.axis();
        let mut mask = 0u16;
        if self.a {
            mask |= buttons::ACTION;
        }
        if self.b {
            mask |= buttons::SECONDARY;
        }
        if self.select {
            mask |= buttons::SELECT;
        }
        if self.start {
            mask |= buttons::START;
        }
        slot.buttons = (slot.buttons & (buttons::BACKGROUNDED | buttons::RESUMED)) | mask;
    }
}
