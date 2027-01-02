//! First-class typed Mattel Intellivision controller format (`IntellivisionPad`) encoding the 16-direction Disc,
//! 3 independent side action buttons, and all 12 telephone-style numeric keypad keys cleanly inside Linterna's
//! deterministic [`Inputs`] without altering replay schemas.

use crate::controller::{ActionButtons, Controller, DiscDir, KeypadKey};
use game::input::canonical_aim;
use game::{Inputs, buttons};

/// Bit offset in [`game::PlayerInput::buttons`] storing the 4-bit [`KeypadKey`] code (`0` = none, `1..=12` = key).
pub const KEYPAD_BUTTON_SHIFT: u16 = 9;
/// Bitmask in [`game::PlayerInput::buttons`] reserved for the 4-bit [`KeypadKey`] code (`bits 9..=12`).
pub const KEYPAD_BUTTON_MASK: u16 = 0x0F << KEYPAD_BUTTON_SHIFT;

/// Exact Q15 unit vectors `[x_east, y_north]` (magnitude `32767`) for the 16 Intellivision Disc directions `0..=15`
/// clockwise from North (`0`).
pub const DISC_AIM_Q15: [[i16; 2]; 16] = [
    [0, 32767],       // 0: N
    [12539, 30273],   // 1: NNE
    [23170, 23170],   // 2: NE
    [30273, 12539],   // 3: ENE
    [32767, 0],       // 4: E
    [30273, -12539],  // 5: ESE
    [23170, -23170],  // 6: SE
    [12539, -30273],  // 7: SSE
    [0, -32767],      // 8: S
    [-12539, -30273], // 9: SSW
    [-23170, -23170], // 10: SW
    [-30273, -12539], // 11: WSW
    [-32767, 0],      // 12: W
    [-30273, 12539],  // 13: WNW
    [-23170, 23170],  // 14: NW
    [-12539, 30273],  // 15: NNW
];

/// Ergonomic typed view of one Mattel Intellivision Hand Controller for game simulation code.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IntellivisionPad {
    /// 16-direction Disc index (`0..=15` clockwise from North = `0`, East = `4`, South = `8`, West = `12`).
    pub disc_dir: Option<u8>,
    /// Typed 16-direction Disc enum matching `disc_dir`.
    pub disc: Option<DiscDir>,
    /// Upper-left / upper-right fire buttons (`buttons::ACTION`).
    pub top_action: bool,
    /// Lower-left side action button (`buttons::SECONDARY`).
    pub left_action: bool,
    /// Lower-right side action button (`buttons::RUN`).
    pub right_action: bool,
    /// 12-key numeric telephone keypad (`0..=9`, `Clear`, `Enter`).
    pub keypad: Option<KeypadKey>,
}

impl IntellivisionPad {
    /// Decodes player `player` (`0..4`) from a Linterna [`Inputs`] frame.
    /// Reads 16-way Disc angle from `Inputs::aim[player]` (falling back to 8-way `players[player].axis` on desktop),
    /// the 3 side action buttons from `ACTION` / `SECONDARY` / `RUN`, and all 12 keypad keys from `buttons` bits `9..=12`.
    pub fn of(inputs: &Inputs, player: usize) -> IntellivisionPad {
        if player >= 4 {
            return IntellivisionPad::default();
        }
        let p = inputs.players[player];
        let disc_dir = if let Some(aim) = inputs.aim(player) {
            quantize_aim_to_disc16(aim)
        } else {
            axis_to_disc16(p.axis)
        };
        let disc = disc_dir.and_then(disc_from_index);
        let keypad = decode_keypad_bits(p.buttons);
        IntellivisionPad {
            disc_dir,
            disc,
            top_action: (p.buttons & buttons::ACTION) != 0,
            left_action: (p.buttons & buttons::SECONDARY) != 0,
            right_action: (p.buttons & buttons::RUN) != 0,
            keypad,
        }
    }

    /// Writes this Intellivision controller state into slot `player` (`0..4`) of `inputs`.
    pub fn write_into(&self, inputs: &mut Inputs, player: usize) {
        if player >= 4 {
            return;
        }
        let dir = self
            .disc
            .or_else(|| self.disc_dir.and_then(disc_from_index));
        let mut btn: u16 = inputs.players[player].buttons
            & !(buttons::ACTION
                | buttons::SECONDARY
                | buttons::RUN
                | buttons::START
                | buttons::BACK
                | KEYPAD_BUTTON_MASK);

        if self.top_action {
            btn |= buttons::ACTION;
        }
        if self.left_action {
            btn |= buttons::SECONDARY;
        }
        if self.right_action {
            btn |= buttons::RUN;
        }
        if let Some(key) = self.keypad {
            btn |= encode_keypad_bits(key);
            match key {
                KeypadKey::Enter => btn |= buttons::START,
                KeypadKey::Clear => btn |= buttons::BACK,
                _ => {}
            }
        }

        inputs.players[player].buttons = btn;
        match dir {
            Some(d) => {
                inputs.players[player].axis = d.axis();
                inputs.aim[player] = canonical_aim(Some(DISC_AIM_Q15[d as usize]));
            }
            None => {
                inputs.players[player].axis = [0, 0];
                inputs.aim[player] = None;
            }
        }
    }

    /// Converts a low-level hardware [`Controller`] state into an [`IntellivisionPad`].
    pub const fn from_controller(ctrl: Controller) -> IntellivisionPad {
        let disc_dir = match ctrl.disc {
            Some(d) => Some(d as u8),
            None => None,
        };
        IntellivisionPad {
            disc_dir,
            disc: ctrl.disc,
            top_action: (ctrl.actions & ActionButtons::TOP) != 0,
            left_action: (ctrl.actions & ActionButtons::BOTTOM_LEFT) != 0,
            right_action: (ctrl.actions & ActionButtons::BOTTOM_RIGHT) != 0,
            keypad: ctrl.keypad,
        }
    }

    /// Converts this [`IntellivisionPad`] back into a hardware [`Controller`].
    pub fn to_controller(&self) -> Controller {
        let mut actions = 0u8;
        if self.top_action {
            actions |= ActionButtons::TOP;
        }
        if self.left_action {
            actions |= ActionButtons::BOTTOM_LEFT;
        }
        if self.right_action {
            actions |= ActionButtons::BOTTOM_RIGHT;
        }
        let disc = self
            .disc
            .or_else(|| self.disc_dir.and_then(disc_from_index));
        Controller {
            disc,
            actions,
            keypad: self.keypad,
        }
    }

    /// Returns the Q15 unit aim vector `[x_east, y_north]` for the active 16-way Disc direction, if pressed.
    pub fn aim_q15(&self) -> Option<[i16; 2]> {
        let idx = self
            .disc
            .map(|d| d as usize)
            .or_else(|| self.disc_dir.map(|d| usize::from(d & 0x0F)))?;
        Some(DISC_AIM_Q15[idx])
    }

    /// Scales the 16-way Disc unit vector by `speed` (in arbitrary integer/sub-pixel units), returning `[vx_east, vy_south]`
    /// ready for top-left-origin 2D screen coordinates (`+x` right, `+y` down).
    pub fn screen_velocity(&self, speed: i32) -> [i32; 2] {
        let Some([qx, qy]) = self.aim_q15() else {
            return [0, 0];
        };
        let vx = (i64::from(qx) * i64::from(speed)) / 32767;
        let vy = (i64::from(-qy) * i64::from(speed)) / 32767;
        [vx as i32, vy as i32]
    }
}

/// Encodes a [`KeypadKey`] into bits `9..=12` of `PlayerInput::buttons`.
pub const fn encode_keypad_bits(key: KeypadKey) -> u16 {
    let code: u16 = match key {
        KeypadKey::Digit(d) if d <= 9 => (d as u16) + 1,
        KeypadKey::Clear => 11,
        KeypadKey::Enter => 12,
        KeypadKey::Digit(_) => 0,
    };
    code << KEYPAD_BUTTON_SHIFT
}

/// Decodes a [`KeypadKey`] from bits `9..=12` of `PlayerInput::buttons`.
pub const fn decode_keypad_bits(buttons_word: u16) -> Option<KeypadKey> {
    match (buttons_word & KEYPAD_BUTTON_MASK) >> KEYPAD_BUTTON_SHIFT {
        1 => Some(KeypadKey::Digit(0)),
        2 => Some(KeypadKey::Digit(1)),
        3 => Some(KeypadKey::Digit(2)),
        4 => Some(KeypadKey::Digit(3)),
        5 => Some(KeypadKey::Digit(4)),
        6 => Some(KeypadKey::Digit(5)),
        7 => Some(KeypadKey::Digit(6)),
        8 => Some(KeypadKey::Digit(7)),
        9 => Some(KeypadKey::Digit(8)),
        10 => Some(KeypadKey::Digit(9)),
        11 => Some(KeypadKey::Clear),
        12 => Some(KeypadKey::Enter),
        _ => None,
    }
}

pub const fn disc_from_index(index: u8) -> Option<DiscDir> {
    match index {
        0 => Some(DiscDir::N),
        1 => Some(DiscDir::NNE),
        2 => Some(DiscDir::NE),
        3 => Some(DiscDir::ENE),
        4 => Some(DiscDir::E),
        5 => Some(DiscDir::ESE),
        6 => Some(DiscDir::SE),
        7 => Some(DiscDir::SSE),
        8 => Some(DiscDir::S),
        9 => Some(DiscDir::SSW),
        10 => Some(DiscDir::SW),
        11 => Some(DiscDir::WSW),
        12 => Some(DiscDir::W),
        13 => Some(DiscDir::WNW),
        14 => Some(DiscDir::NW),
        15 => Some(DiscDir::NNW),
        _ => None,
    }
}

fn quantize_aim_to_disc16(aim: [i16; 2]) -> Option<u8> {
    if aim == [0, 0] {
        return None;
    }
    let ax = i64::from(aim[0]);
    let ay = i64::from(aim[1]);
    let mut best_dir = 0u8;
    let mut best_dot = i64::MIN;
    for (dir, &[ux, uy]) in DISC_AIM_Q15.iter().enumerate() {
        let dot = ax * i64::from(ux) + ay * i64::from(uy);
        if dot > best_dot {
            best_dot = dot;
            best_dir = dir as u8;
        }
    }
    Some(best_dir)
}

const fn axis_to_disc16(axis: [i8; 2]) -> Option<u8> {
    match [axis[0].signum(), axis[1].signum()] {
        [0, 1] => Some(0),
        [1, 1] => Some(2),
        [1, 0] => Some(4),
        [1, -1] => Some(6),
        [0, -1] => Some(8),
        [-1, -1] => Some(10),
        [-1, 0] => Some(12),
        [-1, 1] => Some(14),
        _ => None,
    }
}
