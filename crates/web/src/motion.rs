//! A phone browser's motion events as motion readings (phone input contract).
//!
//! The DOM glue and the question to the player live in the `browser` submodule on wasm targets. Everything here is
//! plain code: the angles of `deviceorientation` give the way down, and the rates of `devicemotion` the turning.

use runtime::input::{MotionReading, ScreenTurn};

const METERS_PER_SECOND_SQUARED: f64 = 9.80665;
/// A longer time than this between two events is a sensor that stopped, in milliseconds.
const GAP_MILLIS: f64 = 1000.0;

/// The turn for `screen.orientation.angle`, or for the older `window.orientation`, which says -90 for 270. Both count
/// counter-clockwise from the way the phone is usually held.
pub fn screen_turn(angle: i32) -> Option<ScreenTurn> {
    match angle.rem_euclid(360) {
        0 => Some(ScreenTurn::None),
        90 => Some(ScreenTurn::Left),
        180 => Some(ScreenTurn::Half),
        270 => Some(ScreenTurn::Right),
        _ => None,
    }
}

/// Adds up a browser's motion events between frames.
#[derive(Clone, Debug, Default)]
pub struct WebMotion {
    /// The way down, in g; `None` until an event with angles in it.
    down: Option<[f32; 3]>,
    /// The time of the last `devicemotion` event.
    last: Option<f64>,
    turned: [f64; 3],
    seconds: f64,
    /// The hardest push since the last reading, and the latest.
    peak: Option<f64>,
    push: f64,
    fresh: bool,
}

impl WebMotion {
    /// A `deviceorientation` event. The angles turn a phone lying flat about its z axis (alpha), then its own x (beta)
    /// and then its own y (gamma); alpha does not move the way down. A browser with no sensor reports `None`.
    pub fn orientation(&mut self, beta: Option<f64>, gamma: Option<f64>) {
        let (Some(beta), Some(gamma)) = (number(beta), number(gamma)) else {
            return;
        };
        let ((sin_b, cos_b), (sin_g, cos_g)) =
            (beta.to_radians().sin_cos(), gamma.to_radians().sin_cos());
        self.down = Some([cos_b * sin_g, -sin_b, -cos_b * cos_g].map(|v| v as f32));
        self.fresh = true;
    }

    /// A `devicemotion` event at `millis`: `rotationRate`'s alpha, beta and gamma, which are about x, y and z in
    /// degrees a second, and `acceleration`, which leaves gravity out. A value the phone lacks counts as zero.
    pub fn motion(&mut self, rate: [Option<f64>; 3], acceleration: [Option<f64>; 3], millis: f64) {
        let passed = self.last.replace(millis).map_or(0.0, |last| millis - last);
        if passed > 0.0 && passed <= GAP_MILLIS {
            for (sum, rate) in self.turned.iter_mut().zip(rate) {
                *sum += number(rate).unwrap_or(0.0) * passed / 1000.0;
            }
            self.seconds += passed / 1000.0;
        }
        let squares = acceleration.map(|v| number(v).unwrap_or(0.0).powi(2));
        self.push = squares.iter().sum::<f64>().sqrt() / METERS_PER_SECOND_SQUARED;
        self.peak = Some(self.peak.map_or(self.push, |peak| peak.max(self.push)));
        self.fresh = true;
    }

    /// Forgets the turning and the push, for a page in the background. The way down is kept and reported again,
    /// because a browser reports the angles only when they change.
    pub fn rest(&mut self) {
        *self = WebMotion {
            down: self.down,
            fresh: true,
            ..WebMotion::default()
        };
    }

    /// The reading since the last one, or `None` when no event came or none has told the way down.
    pub fn reading(&mut self) -> Option<MotionReading> {
        let fresh = std::mem::take(&mut self.fresh);
        let turned = std::mem::take(&mut self.turned);
        let seconds = std::mem::take(&mut self.seconds);
        let push = self.peak.take().unwrap_or(self.push);
        let down = self.down.filter(|_| fresh)?;
        Some(MotionReading {
            down,
            turned: turned.map(|v| v as f32),
            push: push as f32,
            seconds: seconds as f32,
        })
    }
}

fn number(value: Option<f64>) -> Option<f64> {
    value.filter(|v| v.is_finite())
}

#[cfg(target_arch = "wasm32")]
mod browser;

#[cfg(target_arch = "wasm32")]
pub(crate) use browser::screen_angle;

#[cfg(target_arch = "wasm32")]
pub use browser::MotionSensor;
