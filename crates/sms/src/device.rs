//! Host / hardware adapter trait for running a Sega Master System game with [`Runner`](crate::Runner).

use crate::pad::{ConsoleButtons, SmsPad};
use crate::vdp::VdpFrame;

/// One Sega Master System host (an in-memory [`Pretend`](crate::Pretend) test rig or hardware wrapper).
pub trait Device {
    /// Monotonic clock in microseconds.
    fn now_micros(&mut self) -> u64;
    /// Current state of Player 1 pad, Player 2 pad, and console Pause/Reset buttons.
    fn pads(&mut self) -> (SmsPad, SmsPad, ConsoleButtons);
    /// Presents the projected Mode-4 VDP frame.
    fn show(&mut self, frame: &VdpFrame);
    /// Sends SN76489 PSG command bytes to port `0x7F`.
    fn psg_write(&mut self, bytes: &[u8]);
    /// Writes a diagnostic log line.
    fn log(&mut self, line: &str);
}
