//! Authentic Sega Master System 2-player control pads (`0xDC` / `0xDD`) and console `PAUSE` (`NMI`) / `RESET` buttons.

use game::{ButtonEdges, Inputs, StateHasher, buttons};
use serde::{Deserialize, Serialize};

/// Idle active-low state of I/O port `0xDC` (all Joypad 1 buttons and Joypad 2 Up/Down released).
pub const PORT_DC_IDLE: u8 = 0xFF;
/// Idle active-low state of I/O port `0xDD` (Joypad 2 Left/Right/1/2 and Console Reset released).
pub const PORT_DD_IDLE: u8 = 0xFF;

/// Port `0xDC` active-low bit masks (`0` = pressed, `1` = released).
pub mod port_dc {
    pub const P1_UP: u8 = 1 << 0;
    pub const P1_DOWN: u8 = 1 << 1;
    pub const P1_LEFT: u8 = 1 << 2;
    pub const P1_RIGHT: u8 = 1 << 3;
    pub const P1_BUTTON_1: u8 = 1 << 4;
    pub const P1_BUTTON_2: u8 = 1 << 5;
    pub const P2_UP: u8 = 1 << 6;
    pub const P2_DOWN: u8 = 1 << 7;
}

/// Port `0xDD` active-low bit masks (`0` = pressed, `1` = released).
pub mod port_dd {
    pub const P2_LEFT: u8 = 1 << 0;
    pub const P2_RIGHT: u8 = 1 << 1;
    pub const P2_BUTTON_1: u8 = 1 << 2;
    pub const P2_BUTTON_2: u8 = 1 << 3;
    pub const CONSOLE_RESET: u8 = 1 << 4;
    pub const CONT: u8 = 1 << 5;
    pub const P1_TH: u8 = 1 << 6;
    pub const P2_TH: u8 = 1 << 7;
}

/// Console-mounted Master System buttons (`PAUSE` triggers Z80 `NMI` at `0x0066`; `RESET` is port `0xDD` bit 4).
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
pub struct ConsoleButtons {
    pub pause: bool,
    pub reset: bool,
}

impl ConsoleButtons {
    /// Reads the console `PAUSE` (`buttons::START`) and `RESET` (`buttons::BACK`) flags from player one's input.
    pub fn from_inputs(inputs: &Inputs) -> ConsoleButtons {
        let held = inputs.players[0].buttons;
        ConsoleButtons {
            pause: held & buttons::SMS_PAUSE != 0,
            reset: held & buttons::SMS_RESET != 0,
        }
    }

    /// Shorthand for [`ConsoleButtons::from_inputs`].
    pub fn of(inputs: &Inputs) -> ConsoleButtons {
        Self::from_inputs(inputs)
    }

    /// Writes console `PAUSE` and `RESET` deterministically into `inputs.players[0].buttons`.
    pub fn write_into(&self, inputs: &mut Inputs) {
        let mask = buttons::SMS_PAUSE | buttons::SMS_RESET;
        inputs.players[0].buttons &= !mask;
        if self.pause {
            inputs.players[0].buttons |= buttons::SMS_PAUSE;
        }
        if self.reset {
            inputs.players[0].buttons |= buttons::SMS_RESET;
        }
    }
}

/// One Sega Master System control pad (`Up`, `Down`, `Left`, `Right`, `1` / `Start`, `2`) plus console `Pause` and `Reset`.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
pub struct SmsPad {
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
    /// Button `1` (`Start / 1` on the Master System pad), mapped to [`buttons::ACTION`].
    pub button_1: bool,
    /// Button `2` on the Master System pad, mapped to [`buttons::SECONDARY`].
    pub button_2: bool,
    /// Console `PAUSE` button (`NMI` at `0x0066` on hardware), mapped on player 0 to [`buttons::START`].
    pub pause: bool,
    /// Console `RESET` button (port `0xDD` bit 4 active-low on hardware), mapped on player 0 to [`buttons::BACK`].
    pub reset: bool,
}

impl SmsPad {
    /// Reads `player`'s Master System control pad (`0` for Player 1, `1` for Player 2) from `inputs`.
    pub fn from_inputs(inputs: &Inputs, player: usize) -> SmsPad {
        let Some(slot) = inputs.players.get(player) else {
            return SmsPad::default();
        };
        let console = if player == 0 {
            ConsoleButtons::from_inputs(inputs)
        } else {
            ConsoleButtons {
                pause: slot.buttons & buttons::SMS_PAUSE != 0,
                reset: slot.buttons & buttons::SMS_RESET != 0,
            }
        };
        SmsPad {
            up: slot.axis[1] > 0,
            down: slot.axis[1] < 0,
            left: slot.axis[0] < 0,
            right: slot.axis[0] > 0,
            button_1: slot.buttons & buttons::SMS_BUTTON_1 != 0,
            button_2: slot.buttons & buttons::SMS_BUTTON_2 != 0,
            pause: console.pause,
            reset: console.reset,
        }
    }

    /// Ergonomic shorthand for [`SmsPad::from_inputs`]: `let p1 = SmsPad::of(inputs, 0);`.
    pub fn of(inputs: &Inputs, player: usize) -> SmsPad {
        Self::from_inputs(inputs, player)
    }

    /// Horizontal (`-1` left, `+1` right) and vertical (`-1` down, `+1` up) axis pair matching `PlayerInput::axis`.
    pub fn axis(&self) -> [i8; 2] {
        [
            i8::from(self.right) - i8::from(self.left),
            i8::from(self.up) - i8::from(self.down),
        ]
    }

    /// Writes this control pad's state into `inputs.players[player]` (and console Pause/Reset onto player 0).
    pub fn write_into(&self, player: usize, inputs: &mut Inputs) {
        if let Some(slot) = inputs.players.get_mut(player) {
            slot.axis = self.axis();
            slot.buttons &= !(buttons::SMS_BUTTON_1 | buttons::SMS_BUTTON_2);
            if self.button_1 {
                slot.buttons |= buttons::SMS_BUTTON_1;
            }
            if self.button_2 {
                slot.buttons |= buttons::SMS_BUTTON_2;
            }
        }
        if player == 0 {
            ConsoleButtons {
                pause: self.pause,
                reset: self.reset,
            }
            .write_into(inputs);
        } else {
            if self.pause {
                inputs.players[0].buttons |= buttons::SMS_PAUSE;
            }
            if self.reset {
                inputs.players[0].buttons |= buttons::SMS_RESET;
            }
        }
    }

    fn dpad_bits(&self) -> u8 {
        u8::from(self.up)
            | (u8::from(self.down) << 1)
            | (u8::from(self.left) << 2)
            | (u8::from(self.right) << 3)
    }

    fn from_bits(dpad: u8, btn_bits: u16, console_on_p0: bool) -> SmsPad {
        SmsPad {
            up: dpad & (1 << 0) != 0,
            down: dpad & (1 << 1) != 0,
            left: dpad & (1 << 2) != 0,
            right: dpad & (1 << 3) != 0,
            button_1: btn_bits & buttons::SMS_BUTTON_1 != 0,
            button_2: btn_bits & buttons::SMS_BUTTON_2 != 0,
            pause: console_on_p0 && (btn_bits & buttons::SMS_PAUSE != 0),
            reset: console_on_p0 && (btn_bits & buttons::SMS_RESET != 0),
        }
    }
}

/// Encodes two Master System control pads and console buttons into active-low hardware ports `(port_dc, port_dd, pause_nmi)`.
pub fn encode_ports(p1: SmsPad, p2: SmsPad, console: ConsoleButtons) -> (u8, u8, bool) {
    let mut dc = PORT_DC_IDLE;
    let mut dd = PORT_DD_IDLE;
    for (down, bit) in [
        (p1.up, port_dc::P1_UP),
        (p1.down, port_dc::P1_DOWN),
        (p1.left, port_dc::P1_LEFT),
        (p1.right, port_dc::P1_RIGHT),
        (p1.button_1, port_dc::P1_BUTTON_1),
        (p1.button_2, port_dc::P1_BUTTON_2),
        (p2.up, port_dc::P2_UP),
        (p2.down, port_dc::P2_DOWN),
    ] {
        if down {
            dc &= !bit;
        }
    }
    let reset = console.reset || p1.reset || p2.reset;
    for (down, bit) in [
        (p2.left, port_dd::P2_LEFT),
        (p2.right, port_dd::P2_RIGHT),
        (p2.button_1, port_dd::P2_BUTTON_1),
        (p2.button_2, port_dd::P2_BUTTON_2),
        (reset, port_dd::CONSOLE_RESET),
    ] {
        if down {
            dd &= !bit;
        }
    }
    let pause_nmi = console.pause || p1.pause || p2.pause;
    (dc, dd, pause_nmi)
}

/// Decodes active-low hardware ports `0xDC` and `0xDD` plus the Z80 `0x0066` `PAUSE` NMI latch into typed controllers.
pub fn decode_ports(
    port_dc_val: u8,
    port_dd_val: u8,
    pause_nmi: bool,
) -> (SmsPad, SmsPad, ConsoleButtons) {
    let low_dc = |mask: u8| (port_dc_val & mask) == 0;
    let low_dd = |mask: u8| (port_dd_val & mask) == 0;
    let console = ConsoleButtons {
        pause: pause_nmi,
        reset: low_dd(port_dd::CONSOLE_RESET),
    };
    let p1 = SmsPad {
        up: low_dc(port_dc::P1_UP),
        down: low_dc(port_dc::P1_DOWN),
        left: low_dc(port_dc::P1_LEFT),
        right: low_dc(port_dc::P1_RIGHT),
        button_1: low_dc(port_dc::P1_BUTTON_1),
        button_2: low_dc(port_dc::P1_BUTTON_2),
        pause: console.pause,
        reset: console.reset,
    };
    let p2 = SmsPad {
        up: low_dc(port_dc::P2_UP),
        down: low_dc(port_dc::P2_DOWN),
        left: low_dd(port_dd::P2_LEFT),
        right: low_dd(port_dd::P2_RIGHT),
        button_1: low_dd(port_dd::P2_BUTTON_1),
        button_2: low_dd(port_dd::P2_BUTTON_2),
        pause: false,
        reset: false,
    };
    (p1, p2, console)
}

/// Edge detector for 2-player Master System D-pads, Buttons 1 & 2, and console Pause/Reset.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
pub struct SmsPadEdges {
    previous_dpad: [u8; 2],
    current_dpad: [u8; 2],
    buttons: ButtonEdges,
}

impl SmsPadEdges {
    /// Advances edge state to this tick's `inputs`.
    pub fn update(&mut self, inputs: &Inputs) {
        self.previous_dpad = self.current_dpad;
        self.current_dpad = [
            SmsPad::from_inputs(inputs, 0).dpad_bits(),
            SmsPad::from_inputs(inputs, 1).dpad_bits(),
        ];
        self.buttons.update(inputs);
    }

    /// Underlying [`ButtonEdges`] tracker.
    pub fn button_edges(&self) -> &ButtonEdges {
        &self.buttons
    }

    /// Directions and buttons that transitioned from up to down on this tick for `player`.
    pub fn pressed(&self, player: usize) -> SmsPad {
        let [prev_d, cur_d] = self.dpad_of(player);
        let dpad = cur_d & !prev_d;
        let btn = self.buttons.pressed_bits(player);
        let p0_console = if player == 0 {
            btn
        } else {
            self.buttons.pressed_bits(0) & (buttons::SMS_PAUSE | buttons::SMS_RESET)
        };
        SmsPad::from_bits(
            dpad,
            btn | if player == 0 { p0_console } else { 0 },
            player == 0,
        )
    }

    /// Directions and buttons that transitioned from down to up on this tick for `player`.
    pub fn released(&self, player: usize) -> SmsPad {
        let [prev_d, cur_d] = self.dpad_of(player);
        let dpad = prev_d & !cur_d;
        let mut rel_bits = 0u16;
        for bit in [
            buttons::SMS_BUTTON_1,
            buttons::SMS_BUTTON_2,
            buttons::SMS_PAUSE,
            buttons::SMS_RESET,
        ] {
            if self.buttons.released(player, bit) {
                rel_bits |= bit;
            }
        }
        SmsPad::from_bits(dpad, rel_bits, player == 0)
    }

    /// Directions and buttons held down on this tick for `player`.
    pub fn held(&self, player: usize) -> SmsPad {
        let [_, cur_d] = self.dpad_of(player);
        let mut held_bits = 0u16;
        for bit in [
            buttons::SMS_BUTTON_1,
            buttons::SMS_BUTTON_2,
            buttons::SMS_PAUSE,
            buttons::SMS_RESET,
        ] {
            if self.buttons.held(player, bit) {
                held_bits |= bit;
            }
        }
        SmsPad::from_bits(cur_d, held_bits, player == 0)
    }

    /// Hashes the edge detector state deterministically into `h`.
    pub fn hash_into(&self, h: &mut StateHasher) {
        h.write_u32(
            u32::from(self.previous_dpad[0])
                | (u32::from(self.previous_dpad[1]) << 8)
                | (u32::from(self.current_dpad[0]) << 16)
                | (u32::from(self.current_dpad[1]) << 24),
        );
        self.buttons.hash_into(h);
    }

    fn dpad_of(&self, player: usize) -> [u8; 2] {
        match (
            self.previous_dpad.get(player),
            self.current_dpad.get(player),
        ) {
            (Some(&p), Some(&c)) => [p, c],
            _ => [0, 0],
        }
    }
}

/// Hardware refresh-to-tick input accumulator for 2-player `0xDC`/`0xDD` ports and `0x0066` Pause NMI pulses.
/// Latches brief presses across 60 Hz VBlanks so lower-tick-rate games (`30`, `20`, `15`, `10` Hz) never drop a tap.
#[derive(Clone, Debug, Default)]
pub struct Pad {
    held_dc_low: u8,
    latched_dc_low: u8,
    held_dd_low: u8,
    latched_dd_low: u8,
    pause_latched: bool,
}

impl Pad {
    /// Polls raw active-low hardware ports `0xDC` and `0xDD` plus whether a `0x0066` Pause NMI occurred.
    pub fn read_ports(&mut self, port_dc_val: u8, port_dd_val: u8, pause_nmi: bool) {
        let dc_down = !port_dc_val;
        let dd_down = !port_dd_val & 0x1F;
        self.held_dc_low = dc_down;
        self.latched_dc_low |= dc_down;
        self.held_dd_low = dd_down;
        self.latched_dd_low |= dd_down;
        self.pause_latched |= pause_nmi;
    }

    /// Polls typed 2-player `SmsPad`s and `ConsoleButtons`.
    pub fn read(&mut self, p1: SmsPad, p2: SmsPad, console: ConsoleButtons) {
        let (dc, dd, nmi) = encode_ports(p1, p2, console);
        self.read_ports(dc, dd, nmi);
    }

    /// Consumes latched taps and current held buttons to form the next tick's [`Inputs`].
    pub fn take(&mut self) -> Inputs {
        let dc_active = self.held_dc_low | core::mem::take(&mut self.latched_dc_low);
        let dd_active = self.held_dd_low | core::mem::take(&mut self.latched_dd_low);
        let pause = core::mem::take(&mut self.pause_latched);
        let (p1, p2, console) = decode_ports(!dc_active, !dd_active, pause);
        let mut inputs = Inputs::default();
        p1.write_into(0, &mut inputs);
        p2.write_into(1, &mut inputs);
        console.write_into(&mut inputs);
        inputs
    }

    /// Clears all held and latched controller states.
    pub fn let_go(&mut self) {
        *self = Pad::default();
    }
}
