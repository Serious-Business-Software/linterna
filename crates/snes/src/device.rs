//! Super NES hardware device abstraction and `$4218/$4219` joypad bit definitions.

use crate::audio::SpcCommand;
use crate::ppu::PpuFrame;
use crate::sram::Sram;

/// Authentic Super NES Auto-Joypad (`$4218` low byte, `$4219` high byte) button bitmasks.
pub mod keys {
    /// `$4219` bit 7: B button.
    pub const B: u16 = 0x8000;
    /// `$4219` bit 6: Y button.
    pub const Y: u16 = 0x4000;
    /// `$4219` bit 5: Select button.
    pub const SELECT: u16 = 0x2000;
    /// `$4219` bit 4: Start button.
    pub const START: u16 = 0x1000;
    /// `$4219` bit 3: D-pad Up.
    pub const UP: u16 = 0x0800;
    /// `$4219` bit 2: D-pad Down.
    pub const DOWN: u16 = 0x0400;
    /// `$4219` bit 1: D-pad Left.
    pub const LEFT: u16 = 0x0200;
    /// `$4219` bit 0: D-pad Right.
    pub const RIGHT: u16 = 0x0100;
    /// `$4218` bit 7: A button.
    pub const A: u16 = 0x0080;
    /// `$4218` bit 6: X button.
    pub const X: u16 = 0x0040;
    /// `$4218` bit 5: L shoulder button.
    pub const L: u16 = 0x0020;
    /// `$4218` bit 4: R shoulder button.
    pub const R: u16 = 0x0010;
    /// All 12 standard SNES controller buttons (`$FFF0`); low nibble `$000F` is the device signature (`0` for joypad).
    pub const BUTTON_MASK: u16 = 0xFFF0;
}

/// `PlayerInput::buttons` bits mapped to the Super NES L and R shoulder buttons.
pub mod snes_buttons {
    /// Left shoulder (`keys::L`), mapped to `game::buttons::SHOULDER_L` (`1 << 7`).
    pub const L: u16 = game::buttons::SHOULDER_L;
    /// Right shoulder (`keys::R`), mapped to `game::buttons::SHOULDER_R` (`1 << 8`).
    pub const R: u16 = game::buttons::SHOULDER_R;
}

/// State of one Super NES controller at one display refresh.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Joypad {
    /// Buttons held right now (`keys::*`).
    pub held: u16,
    /// Buttons pressed since the previous device read, even if already released.
    pub pressed: u16,
}

/// Host or hardware adapter driving [`Runner`](crate::Runner).
pub trait Device {
    /// Monotonic clock in microseconds.
    fn now_micros(&mut self) -> u64;
    /// Unix epoch timestamp in milliseconds for save metadata (0 when unknown, as on bare SNES hardware).
    fn unix_millis(&mut self) -> u64;
    /// Reads Player 1 and Player 2 joypads.
    fn joypads(&mut self) -> [Joypad; 2];
    /// Delivers the projected S-PPU Mode 1 hardware frame for VBlank DMA / display.
    fn show(&mut self, frame: &PpuFrame);
    /// Sends synthesized audio commands to the SPC700 / S-DSP over `$2140..$2143`.
    fn play_audio(&mut self, commands: &[SpcCommand]);
    /// Battery-backed cartridge SRAM (`$70:0000..`).
    fn sram(&mut self) -> &mut Sram;
    /// Diagnostic log sink (no-op on bare cartridge hardware, captured in tests).
    fn log(&mut self, line: &str);
}
