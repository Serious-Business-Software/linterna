//! An in-memory Mattel Intellivision device for deterministic headless tests.

use crate::controller::Controller;
use crate::device::Device;
use crate::render::{PIXEL_COUNT, render_indices, render_rgba};
use crate::stic::{SCREEN_WIDTH, SticFrame};
use alloc::string::String;
use alloc::vec::Vec;

/// In-memory Intellivision test harness controlling clock and dual hand controllers, and capturing STIC/PSG output.
#[derive(Clone, Debug, Default)]
pub struct Pretend {
    pub clock: u64,
    pub controllers: [Controller; 2],
    pub frames: u32,
    pub last_frame: SticFrame,
    pub log: Vec<String>,
}

impl Pretend {
    /// Software-renders the last presented [`SticFrame`] as `160 x 96` RGBA8 bytes.
    pub fn rgba(&self) -> Vec<u8> {
        render_rgba(&self.last_frame)
    }

    /// Returns the 4-bit STIC palette color index (`0..=15`) at screen pixel `(x, y)`.
    pub fn pixel_color(&self, x: usize, y: usize) -> u8 {
        let mut indices = [0u8; PIXEL_COUNT];
        render_indices(&self.last_frame, &mut indices);
        indices[y * SCREEN_WIDTH + x]
    }
}

impl Device for Pretend {
    fn now_micros(&mut self) -> u64 {
        self.clock
    }

    fn controllers(&mut self) -> [Controller; 2] {
        self.controllers
    }

    fn present(&mut self, frame: &SticFrame) {
        self.last_frame = frame.clone();
        self.frames += 1;
    }

    fn log(&mut self, line: &str) {
        self.log.push(String::from(line));
    }
}
