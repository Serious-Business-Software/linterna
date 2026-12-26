//! A phone's sensor readings as the motion a tick records (phone input contract).
//!
//! A host hands [`MotionSampler::read`] each reading in the phone's own axes and says how the screen is turned; the
//! runner takes one [`Motion`] a tick. Turning is added up between ticks, so it does not depend on the frame rate.

use game::motion::Motion;

/// Steps of `Motion::down` to one g, and of `Motion::push`.
const DOWN_STEPS: f64 = 64.0;
const PUSH_STEPS: f32 = 16.0;
/// How far a reading must be from a recorded `down` value, in steps, to change it.
const DOWN_SLACK: f64 = 0.75;
/// Turning slower than this many degrees a second is a sensor's drift, not the player.
const STILL_DEGREES_PER_SECOND: f64 = 0.5;

/// How the screen is turned from the way the phone's sensors have it. A phone's own x axis is to the right and y up
/// when it is held its usual way (most phones upright), and stays with the phone when the screen turns.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScreenTurn {
    #[default]
    None,
    /// The phone is a quarter turn to the left (counter-clockwise), so its top is at the player's left.
    Left,
    Half,
    /// The phone is a quarter turn to the right (clockwise), so its top is at the player's right.
    Right,
}

impl ScreenTurn {
    /// A vector in the phone's axes, in the player's.
    pub(super) fn apply(self, [x, y, z]: [f32; 3]) -> [f32; 3] {
        match self {
            ScreenTurn::None => [x, y, z],
            ScreenTurn::Left => [-y, x, z],
            ScreenTurn::Half => [-x, -y, z],
            ScreenTurn::Right => [y, -x, z],
        }
    }
}

/// One sensor reading, in the phone's own axes: x to its right, y to its top and z out of its screen.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MotionReading {
    /// The way down, in g: `[0, 0, -1]` flat on a table facing up.
    pub down: [f32; 3],
    /// How far the phone turned since the last reading about each axis, in degrees, right-handed.
    pub turned: [f32; 3],
    /// How hard the phone is being moved, without gravity, in g.
    pub push: f32,
    /// The time since the last reading.
    pub seconds: f32,
}

/// Turns readings into each tick's [`Motion`].
#[derive(Clone, Debug, Default)]
pub struct MotionSampler {
    turn: ScreenTurn,
    /// The recorded way down; `None` before the first reading and after the screen turns.
    down: Option<[i8; 3]>,
    /// Turning not yet recorded, in hundredths of a degree.
    turned: [f64; 3],
    /// The hardest push since the last tick, and the last one read.
    peak: Option<f32>,
    push: f32,
}

impl MotionSampler {
    /// Sets how the screen is turned, for the readings from now on.
    pub fn set_turn(&mut self, turn: ScreenTurn) {
        if turn != self.turn {
            self.turn = turn;
            self.drop_turning();
        }
    }

    /// Takes in one reading. One that holds anything but numbers is ignored.
    pub fn read(&mut self, reading: MotionReading) {
        let MotionReading {
            down,
            turned,
            push,
            seconds,
        } = reading;
        let mut parts = down.into_iter().chain(turned).chain([push, seconds]);
        if !parts.all(f32::is_finite) {
            return;
        }
        let steps = self.turn.apply(down).map(|g| f64::from(g) * DOWN_STEPS);
        let held = self.down;
        self.down = Some(std::array::from_fn(|axis| match held {
            Some(held) if (steps[axis] - f64::from(held[axis])).abs() <= DOWN_SLACK => held[axis],
            _ => steps[axis].round().clamp(-127.0, 127.0) as i8,
        }));
        let turned = self.turn.apply(turned).map(f64::from);
        let far = turned.iter().map(|d| d * d).sum::<f64>().sqrt();
        if far >= STILL_DEGREES_PER_SECOND * f64::from(seconds) {
            for (sum, degrees) in self.turned.iter_mut().zip(turned) {
                *sum += degrees * 100.0;
            }
        }
        self.push = push.max(0.0);
        self.peak = Some(self.peak.unwrap_or(0.0).max(self.push));
    }

    /// Throws away the turning and the push that no tick has taken, for when the game is not taking input.
    pub fn drop_turning(&mut self) {
        self.turned = [0.0; 3];
        self.peak = None;
    }

    /// The sensor stopped: there is no motion until the next reading.
    pub fn stop(&mut self) {
        *self = MotionSampler {
            turn: self.turn,
            ..MotionSampler::default()
        };
    }

    /// The motion one tick records, or `None` with no sensor. The first tick after a reading gets all of the turning,
    /// and the part too small to record waits for the next.
    pub fn take(&mut self) -> Option<Motion> {
        let down = self.down?;
        let most = f64::from(i16::MAX);
        let turned = self.turned.map(|sum| sum.trunc().clamp(-most, most));
        for sum in &mut self.turned {
            *sum = sum.fract();
        }
        let push = self.peak.take().unwrap_or(self.push);
        Some(Motion {
            down,
            turned: turned.map(|v| v as i16),
            push: (push * PUSH_STEPS).round().min(255.0) as u8,
        })
    }
}
