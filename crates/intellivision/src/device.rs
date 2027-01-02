//! Host / emulator device boundary for [`Runner`](crate::Runner).

use crate::controller::Controller;
use crate::stic::SticFrame;

/// One Mattel Intellivision host or hardware test harness.
pub trait Device {
    /// Monotonic clock in microseconds.
    fn now_micros(&mut self) -> u64;
    /// Current state of Left (`0`) and Right (`1`) Hand Controllers.
    fn controllers(&mut self) -> [Controller; 2];
    /// Presents the newly projected STIC + PSG hardware frame.
    fn present(&mut self, frame: &SticFrame);
    /// Emits a diagnostic line for unsupported host features.
    fn log(&mut self, line: &str);
}
