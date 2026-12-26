//! The desktop stand-in for a handheld's crank: the mouse wheel turns it, and `[` and `]` turn it steadily, so a game
//! that takes a crank can be made and played on a computer.

use super::{DeviceEvent, HostEvent, KeyCode};
use game::Crank;

/// Degrees for one step of a wheel. Scrolling up turns it clockwise.
const DEGREES_PER_LINE: f32 = 15.0;
/// Degrees for one pixel scrolled on a trackpad.
const DEGREES_PER_PIXEL: f32 = 0.3;
/// Degrees a second while a key is held.
const KEY_SPEED: f32 = 180.0;

/// A pretend crank, straight up and never folded away.
#[derive(Clone, Debug, Default)]
pub struct CrankKeys {
    /// Whether `[` (anticlockwise) and `]` (clockwise) are down.
    held: [bool; 2],
    angle: u16,
    /// Turned since the last tick, in hundredths of a degree.
    turned: f32,
}

impl CrankKeys {
    /// Follows one frame of `seconds`. `dropped` while the game is not taking input: nothing turns then, and a key held
    /// through it counts again once it is pressed again.
    pub fn frame(&mut self, events: &[HostEvent], seconds: f32, dropped: bool) {
        if dropped {
            (self.held, self.turned) = ([false; 2], 0.0);
            return;
        }
        let mut degrees = 0.0;
        for event in events {
            let HostEvent::Device(event) = event else {
                continue;
            };
            match *event {
                DeviceEvent::Key(KeyCode::BracketLeft, down) => self.held[0] = down,
                DeviceEvent::Key(KeyCode::BracketRight, down) => self.held[1] = down,
                DeviceEvent::Focus(false) => self.held = [false; 2],
                DeviceEvent::WheelLines(lines) => degrees += lines * DEGREES_PER_LINE,
                DeviceEvent::WheelPixels(pixels) => degrees += pixels * DEGREES_PER_PIXEL,
                _ => {}
            }
        }
        let [back, on] = self.held.map(|down| if down { KEY_SPEED } else { 0.0 });
        degrees += (on - back) * seconds;
        if degrees.is_finite() {
            self.turned += degrees * 100.0;
        }
    }

    /// The crank for the next tick: all the turning since the last one, except the part too small to record, which
    /// waits. Past the most a tick records (327 degrees), the rest is dropped.
    pub fn take(&mut self) -> Crank {
        let change = self.turned.clamp(f32::from(i16::MIN), f32::from(i16::MAX)) as i16;
        self.turned = self.turned.fract();
        let angle = i32::from(self.angle) + i32::from(change);
        self.angle = angle.rem_euclid(i32::from(Crank::TURN)) as u16;
        Crank {
            angle: self.angle,
            change,
            docked: false,
        }
    }
}
