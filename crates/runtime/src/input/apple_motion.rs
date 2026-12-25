//! Core Motion's samples as motion readings. Plain code, so it is tested on every platform; `ios_native::motion` reads
//! the sensor.

use super::{MotionReading, ScreenTurn};

/// A longer time than this between two samples is a sensor that stopped, not a slow frame, and it may have started
/// again with a new idea of which way is forward.
const GAP_SECONDS: f64 = 1.0;

impl ScreenTurn {
    /// The turn for a `UIInterfaceOrientation`. UIKit names a landscape after the side the content turned to, which
    /// is the other side from the phone: `LandscapeRight` (3) is a phone turned to the left.
    pub fn from_interface_orientation(value: isize) -> Option<ScreenTurn> {
        match value {
            1 => Some(ScreenTurn::None),
            2 => Some(ScreenTurn::Half),
            3 => Some(ScreenTurn::Left),
            4 => Some(ScreenTurn::Right),
            _ => None,
        }
    }
}

/// One `CMDeviceMotion`, in the phone's own axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AppleSample {
    /// `gravity`, which points down, in g.
    pub gravity: [f64; 3],
    /// `userAcceleration`, in g.
    pub push: [f64; 3],
    /// `attitude.quaternion` as x, y, z, w: it takes the phone's axes to fixed ones.
    pub attitude: [f64; 4],
    /// Seconds since the phone started.
    pub timestamp: f64,
}

/// Turns samples into readings: the turning is the change of attitude, so a slow frame loses none.
#[derive(Clone, Debug, Default)]
pub struct AppleMotion {
    timestamp: Option<f64>,
    attitude: Option<[f64; 4]>,
}

impl AppleMotion {
    /// The reading for a sample, or `None` for one already read.
    pub fn reading(&mut self, sample: AppleSample) -> Option<MotionReading> {
        let before = self.timestamp.replace(sample.timestamp);
        if before == Some(sample.timestamp) {
            return None;
        }
        let seconds = before.map_or(0.0, |before| sample.timestamp - before);
        let turned = match self.attitude.replace(sample.attitude) {
            Some(from) if (0.0..=GAP_SECONDS).contains(&seconds) => between(from, sample.attitude),
            _ => [0.0; 3],
        };
        Some(MotionReading {
            down: sample.gravity.map(|v| v as f32),
            turned,
            push: length(sample.push) as f32,
            seconds: seconds as f32,
        })
    }

    /// The sensor stopped: the next sample starts the turning afresh.
    pub fn restart(&mut self) {
        self.attitude = None;
    }
}

fn length(v: [f64; 3]) -> f64 {
    v.iter().map(|v| v * v).sum::<f64>().sqrt()
}

/// The turn from one attitude to another about the phone's own axes, in degrees: the inverse of the first times the
/// second, the short way round.
fn between([ax, ay, az, aw]: [f64; 4], [bx, by, bz, bw]: [f64; 4]) -> [f32; 3] {
    let axis = [
        aw * bx - ax * bw - ay * bz + az * by,
        aw * by + ax * bz - ay * bw - az * bx,
        aw * bz - ax * by + ay * bx - az * bw,
    ];
    let w = aw * bw + ax * bx + ay * by + az * bz;
    let sine = length(axis);
    if sine == 0.0 {
        return [0.0; 3];
    }
    let degrees = 2.0 * sine.atan2(w.abs()).to_degrees() * w.signum();
    axis.map(|v| (v / sine * degrees) as f32)
}
