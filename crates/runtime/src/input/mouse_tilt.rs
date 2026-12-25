//! The desktop stand-in for a phone's sensors in development builds: holding Alt and moving the mouse tilts, so a
//! game that takes motion can be tried without a phone.

use super::{DeviceEvent, KeyCode, MotionReading};

const DEGREES_PER_PIXEL: f32 = 0.25;
/// The furthest it tilts to each side.
const MOST_DEGREES: f32 = 85.0;

/// A pretend phone, held upright until the mouse tilts it. It has no motion until Alt is first held.
#[derive(Clone, Debug, Default)]
pub struct MouseTilt {
    alt: [bool; 2],
    used: bool,
    cursor: Option<[f32; 2]>,
    /// Degrees the right side is down and the top is tipped away.
    tilt: [f32; 2],
    /// The tilt at the last reading.
    read: [f32; 2],
}

impl MouseTilt {
    /// Follows the Alt keys and the pointer.
    pub fn event(&mut self, event: &DeviceEvent) {
        match *event {
            DeviceEvent::Key(KeyCode::AltLeft, down) => self.alt[0] = down,
            DeviceEvent::Key(KeyCode::AltRight, down) => self.alt[1] = down,
            DeviceEvent::Focus(false) => self.alt = [false; 2],
            DeviceEvent::Pointer(px) => {
                if let Some(from) = self.cursor.replace(px).filter(|_| self.held()) {
                    let moved = [px[0] - from[0], from[1] - px[1]];
                    for (tilt, pixels) in self.tilt.iter_mut().zip(moved) {
                        *tilt += pixels * DEGREES_PER_PIXEL;
                        *tilt = tilt.clamp(-MOST_DEGREES, MOST_DEGREES);
                    }
                }
            }
            _ => {}
        }
        self.used |= self.held();
    }

    fn held(&self) -> bool {
        self.alt.contains(&true)
    }

    /// The reading for a frame of `seconds`.
    pub fn reading(&mut self, seconds: f32) -> Option<MotionReading> {
        if !self.used {
            return None;
        }
        let (from, to) = (down(self.read), down(self.tilt));
        self.read = self.tilt;
        // The ground stays where it is, so the phone turned the other way from how the way down moved.
        let cross = [
            to[1] * from[2] - to[2] * from[1],
            to[2] * from[0] - to[0] * from[2],
            to[0] * from[1] - to[1] * from[0],
        ];
        let sine = cross.iter().map(|v| v * v).sum::<f32>().sqrt();
        let cosine: f32 = from.iter().zip(to).map(|(a, b)| a * b).sum();
        let degrees = sine.atan2(cosine).to_degrees();
        Some(MotionReading {
            down: to,
            turned: cross.map(|v| if sine > 0.0 { v / sine * degrees } else { 0.0 }),
            push: 0.0,
            seconds,
        })
    }
}

/// The way down for a phone tilted `right` and `away` degrees from upright.
fn down([right, away]: [f32; 2]) -> [f32; 3] {
    let ([rs, rc], [as_, ac]) = (sin_cos(right), sin_cos(away));
    [rs, -rc * ac, -rc * as_]
}

fn sin_cos(degrees: f32) -> [f32; 2] {
    let (sin, cos) = degrees.to_radians().sin_cos();
    [sin, cos]
}
