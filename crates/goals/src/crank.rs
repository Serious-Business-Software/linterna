//! A bot's hand on the crank of a handheld (rules 6 and 8): what it wants of the handle, and the handle itself, which
//! turns that into the [`Crank`] a device would record.

use game::crank::Crank;

/// What a bot does with the crank. It says how the handle moves, not where it is, so an intent that the skill layer
/// plays late or holds is still a real movement of one handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrankIntent {
    /// Keep turning by this much each tick, in hundredths of a degree, clockwise positive. 0 leaves the handle where
    /// it is.
    Turn(i16),
    /// Turn the handle to `angle` the shorter way, by at most `speed` each tick, and keep it there. Both are in
    /// hundredths of a degree; 0 is straight up and angles grow clockwise.
    Point { angle: u16, speed: u16 },
    /// Folded away in the case. Any other intent folds it out again.
    Dock,
}

impl Default for CrankIntent {
    /// Folded out and still.
    fn default() -> CrankIntent {
        CrankIntent::Turn(0)
    }
}

impl CrankIntent {
    /// Whether it takes a hand: turning or holding the handle does, and leaving it alone or folded away does not.
    pub fn takes_a_hand(self) -> bool {
        !matches!(self, CrankIntent::Turn(0) | CrankIntent::Dock)
    }

    /// Where it points after an error of whole `degrees`. Any other intent is as it was.
    pub(crate) fn off_by(self, degrees: i32) -> CrankIntent {
        match self {
            CrankIntent::Point { angle, speed } => CrankIntent::Point {
                angle: on_the_circle(i32::from(angle) + degrees * 100),
                speed,
            },
            other => other,
        }
    }
}

/// The handle through one run. It starts folded out, straight up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Handle {
    angle: u16,
}

impl Handle {
    /// Moves the handle for one tick and reads it as a device does.
    pub fn step(&mut self, intent: CrankIntent) -> Crank {
        let most = i32::from(i16::MAX);
        let change = match intent {
            CrankIntent::Turn(by) => i32::from(by).max(-most),
            CrankIntent::Point { angle, speed } => {
                let half = i32::from(Crank::TURN / 2);
                let way = i32::from(angle) - i32::from(self.angle);
                let shorter = (way + half).rem_euclid(i32::from(Crank::TURN)) - half;
                let speed = i32::from(speed).min(most);
                shorter.clamp(-speed, speed)
            }
            CrankIntent::Dock => 0,
        };
        self.angle = on_the_circle(i32::from(self.angle) + change);
        Crank {
            angle: self.angle,
            change: change as i16,
            docked: intent == CrankIntent::Dock,
        }
    }
}

fn on_the_circle(angle: i32) -> u16 {
    angle.rem_euclid(i32::from(Crank::TURN)) as u16
}
