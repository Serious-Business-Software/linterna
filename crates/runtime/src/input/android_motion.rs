//! Android's sensor events as motion readings. Plain code, so it is tested on every platform; the game's activity
//! listens to the sensors and `android_native::motion` passes their events on.

use super::{MotionReading, ScreenTurn};

const METERS_PER_SECOND_SQUARED: f32 = 9.80665;
/// How long the accelerometer is averaged over to find the way down, in seconds.
const SMOOTH_SECONDS: f32 = 0.25;
/// A longer time than this between two samples is a sensor that stopped.
const GAP_SECONDS: f32 = 1.0;

impl ScreenTurn {
    /// The turn for a `Surface.ROTATION_*`. Android names the turn of the picture, which is the other way from the
    /// phone, and says `ROTATION_90` (1) is a phone turned counter-clockwise.
    pub fn from_display_rotation(value: i32) -> Option<ScreenTurn> {
        match value {
            0 => Some(ScreenTurn::None),
            1 => Some(ScreenTurn::Left),
            2 => Some(ScreenTurn::Half),
            3 => Some(ScreenTurn::Right),
            _ => None,
        }
    }
}

/// The sensors a game's activity listens to. `Accelerometer` stands in for `Gravity` and `LinearAcceleration` on a
/// phone that lacks either.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AndroidSensor {
    Gravity,
    Gyroscope,
    LinearAcceleration,
    Accelerometer,
}

/// One `SensorEvent`, in the phone's own axes: meters per second squared, or radians per second for the gyroscope.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AndroidSample {
    pub sensor: AndroidSensor,
    pub values: [f32; 3],
    /// `SensorEvent.timestamp`, in nanoseconds.
    pub nanos: i64,
}

/// Adds up samples between frames.
#[derive(Clone, Debug, Default)]
pub struct AndroidMotion {
    /// The way down, in g; `None` until a sensor has told.
    down: Option<[f32; 3]>,
    accelerometer: Option<i64>,
    gyroscope: Option<i64>,
    turned: [f32; 3],
    seconds: f32,
    /// The hardest push since the last reading, and the latest.
    peak: Option<f32>,
    push: f32,
    fresh: bool,
}

impl AndroidMotion {
    pub fn sample(&mut self, sample: AndroidSample) {
        self.fresh = true;
        let g = sample.values.map(|v| v / METERS_PER_SECOND_SQUARED);
        match sample.sensor {
            // Android reports what holds the phone up, so down is the other way.
            AndroidSensor::Gravity => self.down = Some(g.map(|v| -v)),
            AndroidSensor::LinearAcceleration => self.pushed(g),
            AndroidSensor::Gyroscope => {
                let before = self.gyroscope.replace(sample.nanos);
                if let Some(seconds) = seconds_between(before, sample.nanos) {
                    for (sum, rate) in self.turned.iter_mut().zip(sample.values) {
                        *sum += rate.to_degrees() * seconds;
                    }
                    self.seconds += seconds;
                }
            }
            AndroidSensor::Accelerometer => {
                let before = self.accelerometer.replace(sample.nanos);
                let raw = g.map(|v| -v);
                let down = match (self.down, seconds_between(before, sample.nanos)) {
                    (Some(down), Some(seconds)) => {
                        let part = seconds / (SMOOTH_SECONDS + seconds);
                        std::array::from_fn(|i| down[i] + (raw[i] - down[i]) * part)
                    }
                    _ => raw,
                };
                self.down = Some(down);
                self.pushed(std::array::from_fn(|i| raw[i] - down[i]));
            }
        }
    }

    fn pushed(&mut self, g: [f32; 3]) {
        self.push = g.iter().map(|v| v * v).sum::<f32>().sqrt();
        self.peak = Some(self.peak.map_or(self.push, |peak| peak.max(self.push)));
    }

    /// The reading since the last one, or `None` when no sample came or no sensor has told the way down.
    pub fn reading(&mut self) -> Option<MotionReading> {
        let fresh = std::mem::take(&mut self.fresh);
        let turned = std::mem::take(&mut self.turned);
        let seconds = std::mem::take(&mut self.seconds);
        let push = self.peak.take().unwrap_or(self.push);
        let down = self.down.filter(|_| fresh)?;
        Some(MotionReading {
            down,
            turned,
            push,
            seconds,
        })
    }
}

fn seconds_between(before: Option<i64>, now: i64) -> Option<f32> {
    let seconds = now.checked_sub(before?)? as f32 / 1e9;
    (0.0..=GAP_SECONDS).contains(&seconds).then_some(seconds)
}
