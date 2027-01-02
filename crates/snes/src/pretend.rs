//! In-memory Super NES device for headless tests and deterministic verification.

use crate::audio::SpcCommand;
use crate::device::{Device, Joypad};
use crate::ppu::PpuFrame;
use crate::render::render_rgba;
use crate::sram::Sram;
use alloc::string::String;
use alloc::vec::Vec;

/// In-memory Super NES test harness implementing [`Device`].
#[derive(Clone, Debug, Default)]
pub struct Pretend {
    /// Monotonic clock in microseconds.
    pub clock: u64,
    /// Optional Unix timestamp in milliseconds for save metadata.
    pub date: u64,
    /// Player 1 and Player 2 controllers (`pressed` is consumed on each read).
    pub pads: [Joypad; 2],
    /// The cartridge RAM that the battery keeps.
    pub sram: Sram,
    /// Every SPC700 audio command emitted so far.
    pub audio: Vec<SpcCommand>,
    /// Number of frames presented to `show`.
    pub shows: u32,
    /// Copy of the most recently presented [`PpuFrame`].
    pub display: PpuFrame,
    /// Diagnostic log lines recorded by the runner.
    pub log: Vec<String>,
}

impl Pretend {
    /// Renders the latest S-PPU Mode 1 hardware state into a `256 x 224` RGBA image.
    pub fn rgba(&self) -> Vec<u8> {
        render_rgba(&self.display)
    }
}

impl Device for Pretend {
    fn now_micros(&mut self) -> u64 {
        self.clock
    }

    fn unix_millis(&mut self) -> u64 {
        self.date
    }

    fn joypads(&mut self) -> [Joypad; 2] {
        let now = self.pads;
        self.pads[0].pressed = 0;
        self.pads[1].pressed = 0;
        now
    }

    fn show(&mut self, frame: &PpuFrame) {
        self.display = frame.clone();
        self.shows += 1;
    }

    fn play_audio(&mut self, commands: &[SpcCommand]) {
        self.audio.extend_from_slice(commands);
    }

    fn sram(&mut self) -> &mut Sram {
        &mut self.sram
    }

    fn log(&mut self, line: &str) {
        self.log.push(line.into());
    }
}
