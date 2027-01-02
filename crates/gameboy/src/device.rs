//! The Game Boy hardware seam as the portable runner sees it.

use alloc::string::String;
use alloc::vec::Vec;

/// Bit flags for the eight Game Boy buttons, matching the combined D-pad (low nibble)
/// and action/system buttons (high nibble) read from `P1`/`JOYP` (`0xFF00`).
pub mod keys {
    pub const RIGHT: u8 = 0x01;
    pub const LEFT: u8 = 0x02;
    pub const UP: u8 = 0x04;
    pub const DOWN: u8 = 0x08;
    /// Mapped to `game::buttons::ACTION`.
    pub const A: u8 = 0x10;
    /// Mapped to `game::buttons::SECONDARY`.
    pub const B: u8 = 0x20;
    /// Mapped to `game::buttons::BACK`.
    pub const SELECT: u8 = 0x40;
    /// Mapped to `game::buttons::START`.
    pub const START: u8 = 0x80;
}

/// Current held and newly pressed Game Boy buttons as bitmasks of [`keys`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Buttons {
    pub held: u8,
    pub pressed: u8,
}

/// Battery-backed Cartridge External RAM (`0xA000..0xBFFF`) slot storage.
pub trait Sram {
    /// Reads the saved bytes for `slot`, or `None` when the slot has no valid save.
    fn read(&mut self, slot: &str) -> Result<Option<Vec<u8>>, String>;
    /// Atomically writes `bytes` into `slot`.
    fn write(&mut self, slot: &str, bytes: &[u8]) -> Result<(), String>;
    /// Removes `slot`, returning `true` when a saved entry existed.
    fn remove(&mut self, slot: &str) -> Result<bool, String>;
    /// Lists all occupied save slot names.
    fn list(&mut self) -> Result<Vec<String>, String>;
}

/// Host or hardware adapter driving [`crate::Runner`].
pub trait Device {
    /// Monotonic microseconds since boot.
    fn now_micros(&mut self) -> u64;
    /// Unix timestamp in milliseconds for save metadata, or `0` on hardware without an RTC.
    fn unix_millis(&mut self) -> u64 {
        0
    }
    /// Latched joypad state since the previous refresh.
    fn buttons(&mut self) -> Buttons;
    /// Presents the newly projected PPU and APU hardware state for this VBlank.
    fn present(&mut self, state: &crate::PpuState);
    /// Battery-backed SRAM save storage.
    fn sram(&mut self) -> &mut dyn Sram;
    /// Diagnostic log sink for unsupported engine features.
    fn log(&mut self, line: &str);
}
