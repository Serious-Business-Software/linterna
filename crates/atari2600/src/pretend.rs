//! An in-memory Atari 2600 device for headless game and engine tests.

use crate::device::{Controls, Device};
use crate::tia::{TiaFrame, render_rgba};
use alloc::string::String;
use alloc::vec::Vec;

/// Headless Atari 2600 test harness capturing TIA frames, audio state, and logs.
#[derive(Clone, Debug, Default)]
pub struct Pretend {
    /// Microseconds elapsed.
    pub clock: u64,
    /// Joystick and switch state read on the next [`Runner::frame`](crate::Runner::frame).
    pub controls: Controls,
    /// Most recently presented [`TiaFrame`].
    pub last_frame: TiaFrame,
    /// Number of frames presented via [`Device::show`].
    pub frames: u32,
    /// Diagnostic messages emitted by the runner.
    pub log: Vec<String>,
}

impl Pretend {
    pub fn new() -> Pretend {
        Pretend::default()
    }

    /// Software-renders [`Pretend::last_frame`] into a `160 x 192` RGBA8 buffer.
    pub fn rgba(&self) -> Vec<u8> {
        render_rgba(&self.last_frame)
    }
}

impl Device for Pretend {
    fn now_micros(&mut self) -> u64 {
        self.clock
    }

    fn controls(&mut self) -> Controls {
        let now = self.controls;
        self.controls.pressed = 0;
        now
    }

    fn show(&mut self, frame: &TiaFrame) {
        self.last_frame.clone_from(frame);
        self.frames += 1;
    }

    fn log(&mut self, line: &str) {
        self.log.push(line.into());
    }
}
