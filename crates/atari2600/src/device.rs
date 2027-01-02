//! The Atari 2600 console device trait and full 2-joystick + console switch hardware bitmasks.

use crate::tia::TiaFrame;

/// Hardware bitmasks for Atari 2600 Player 1 & Player 2 joysticks (`SWCHA` + `INPT4`/`INPT5`)
/// and console switches (`SWCHB`: Game Reset, Game Select, Left/Right Difficulty A/B).
pub mod keys {
    /// Player 1 (Left port) joystick Up (`SWCHA` bit 4 active-low).
    pub const UP: u16 = 1 << 0;
    /// Player 1 (Left port) joystick Down (`SWCHA` bit 5 active-low).
    pub const DOWN: u16 = 1 << 1;
    /// Player 1 (Left port) joystick Left (`SWCHA` bit 6 active-low).
    pub const LEFT: u16 = 1 << 2;
    /// Player 1 (Left port) joystick Right (`SWCHA` bit 7 active-low).
    pub const RIGHT: u16 = 1 << 3;
    /// Player 1 (Left port) Fire button (`INPT4` bit 7 active-low) -> `buttons::ACTION`.
    pub const FIRE: u16 = 1 << 4;
    /// Console `GAME RESET` switch (`SWCHB` bit 0 active-low) -> `buttons::START`.
    pub const RESET: u16 = 1 << 5;
    /// Console `GAME SELECT` switch (`SWCHB` bit 1 active-low) -> `buttons::SECONDARY`.
    pub const SELECT: u16 = 1 << 6;
    /// Console `LEFT DIFFICULTY` switch in `A` / Pro position (`SWCHB` bit 6 high).
    pub const LEFT_DIFF_A: u16 = 1 << 7;
    /// Console `RIGHT DIFFICULTY` switch in `A` / Pro position (`SWCHB` bit 7 high).
    pub const RIGHT_DIFF_A: u16 = 1 << 8;
    /// Player 2 (Right port) joystick Up (`SWCHA` bit 0 active-low).
    pub const P2_UP: u16 = 1 << 9;
    /// Player 2 (Right port) joystick Down (`SWCHA` bit 1 active-low).
    pub const P2_DOWN: u16 = 1 << 10;
    /// Player 2 (Right port) joystick Left (`SWCHA` bit 2 active-low).
    pub const P2_LEFT: u16 = 1 << 11;
    /// Player 2 (Right port) joystick Right (`SWCHA` bit 3 active-low).
    pub const P2_RIGHT: u16 = 1 << 12;
    /// Player 2 (Right port) Fire button (`INPT5` bit 7 active-low).
    pub const P2_FIRE: u16 = 1 << 13;
}

/// Instantaneous and edge-latched Atari 2600 hardware control bits from [`keys`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Controls {
    pub held: u16,
    pub pressed: u16,
}

/// Structured view of all Atari 2600 console switches and Player 1 controls.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Switches {
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
    pub fire: bool,
    pub reset: bool,
    pub select: bool,
    pub left_difficulty_a: bool,
    pub right_difficulty_a: bool,
}

impl Switches {
    pub const fn to_bits(self) -> u16 {
        (if self.up { keys::UP } else { 0 })
            | (if self.down { keys::DOWN } else { 0 })
            | (if self.left { keys::LEFT } else { 0 })
            | (if self.right { keys::RIGHT } else { 0 })
            | (if self.fire { keys::FIRE } else { 0 })
            | (if self.reset { keys::RESET } else { 0 })
            | (if self.select { keys::SELECT } else { 0 })
            | (if self.left_difficulty_a {
                keys::LEFT_DIFF_A
            } else {
                0
            })
            | (if self.right_difficulty_a {
                keys::RIGHT_DIFF_A
            } else {
                0
            })
    }

    pub const fn from_bits(bits: u16) -> Switches {
        Switches {
            up: bits & keys::UP != 0,
            down: bits & keys::DOWN != 0,
            left: bits & keys::LEFT != 0,
            right: bits & keys::RIGHT != 0,
            fire: bits & keys::FIRE != 0,
            reset: bits & keys::RESET != 0,
            select: bits & keys::SELECT != 0,
            left_difficulty_a: bits & keys::LEFT_DIFF_A != 0,
            right_difficulty_a: bits & keys::RIGHT_DIFF_A != 0,
        }
    }
}

/// An Atari 2600 host or test harness driven by [`Runner`](crate::Runner).
pub trait Device {
    /// Monotonic clock in microseconds.
    fn now_micros(&mut self) -> u64;
    /// Current joystick and console switch state.
    fn controls(&mut self) -> Controls;
    /// Presents one projected 262-scanline NTSC [`TiaFrame`] (`160 x 192` visible + 2-channel TIA audio).
    fn show(&mut self, frame: &TiaFrame);
    /// Writes a diagnostic log message (ignored on real 6507 hardware).
    fn log(&mut self, line: &str);
}
