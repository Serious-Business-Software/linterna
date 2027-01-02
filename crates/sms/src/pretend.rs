//! In-memory Sega Master System device for deterministic headless tests.

use crate::device::Device;
use crate::pad::{ConsoleButtons, SmsPad};
use crate::vdp::{SCREEN_WIDTH, VdpFrame, render_rgba};
use alloc::string::String;
use alloc::vec::Vec;

/// Headless Sega Master System test device: set `pad_1`, `pad_2`, `console` and `clock`, then inspect `last_frame`,
/// `rgba`, and `psg_bytes`.
#[derive(Clone, Debug, Default)]
pub struct Pretend {
    pub clock: u64,
    pub pad_1: SmsPad,
    pub pad_2: SmsPad,
    pub console: ConsoleButtons,
    pub shows: u32,
    pub last_frame: Option<VdpFrame>,
    pub psg_bytes: Vec<u8>,
    pub log: Vec<String>,
}

impl Pretend {
    /// Triggers a single-shot console `PAUSE` press (like pressing the Master System's physical NMI Pause button).
    pub fn tap_pause(&mut self) {
        self.console.pause = true;
    }

    /// Renders the last shown [`VdpFrame`] into a `256 x 192` RGBA8 buffer.
    pub fn render_rgba(&self) -> Option<Vec<u8>> {
        self.last_frame.as_ref().map(render_rgba)
    }

    /// Reads the RGBA pixel at `(x, y)` (`0..256`, `0..192`) from the last shown frame.
    pub fn pixel_rgba(&self, x: usize, y: usize) -> Option<[u8; 4]> {
        let rgba = self.render_rgba()?;
        if x >= SCREEN_WIDTH || y * SCREEN_WIDTH + x >= rgba.len() / 4 {
            return None;
        }
        let at = (y * SCREEN_WIDTH + x) * 4;
        Some([rgba[at], rgba[at + 1], rgba[at + 2], rgba[at + 3]])
    }
}

impl Device for Pretend {
    fn now_micros(&mut self) -> u64 {
        self.clock
    }

    fn pads(&mut self) -> (SmsPad, SmsPad, ConsoleButtons) {
        let console = self.console;
        // Physical PAUSE on SMS is an edge-triggered NMI pulse; clear console.pause once sampled.
        self.console.pause = false;
        (self.pad_1, self.pad_2, console)
    }

    fn show(&mut self, frame: &VdpFrame) {
        self.shows += 1;
        self.last_frame = Some(frame.clone());
    }

    fn psg_write(&mut self, bytes: &[u8]) {
        self.psg_bytes.extend_from_slice(bytes);
    }

    fn log(&mut self, line: &str) {
        self.log.push(String::from(line));
    }
}
