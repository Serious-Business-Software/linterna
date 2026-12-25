//! How the player holds and moves a phone (phone input contract), as recorded input. A host fills
//! [`Inputs::motion`](crate::Inputs::motion) only for a game that sets [`Game::MOTION`](crate::Game::MOTION), and it
//! is `None` wherever there is no sensor, no permission or no player holding the device, so a game must be playable
//! without it.
//!
//! [`Tilt`] turns the way down into a stick and [`Shake`] tells a shake. A game keeps them in its state, where they
//! save and hash with the rest.

use crate::{HashState, StateHasher};
use fixed::{Angle, Fx, Vec3Fx};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// How the phone is held and moved, for one tick. Every vector is x to the right, y up and z out of the screen towards
/// the player, as the player sees the game, whichever way round the screen is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Motion {
    /// The way down, 64 to one g: `[0, -64, 0]` is upright, `[0, 0, -64]` is flat on a table facing up.
    pub down: [i8; 3],
    /// How far the phone turned since the last tick about each axis, in hundredths of a degree, right-handed. It is
    /// a sum of every reading, so aiming does not depend on the frame rate.
    pub turned: [i16; 3],
    /// How hard the phone is being moved, in any direction, without gravity, 16 to one g.
    pub push: u8,
}

/// Tilting the phone as a stick, measured from the way the player held it when play began.
///
/// ```
/// use game::motion::{Motion, Tilt};
///
/// let mut tilt = Tilt::default();
/// // Leaned back 45 degrees when play begins, then the right side is dipped 25 degrees or more.
/// tilt.center(Some(Motion { down: [0, -45, -45], ..Motion::default() }));
/// let [x, y] = tilt.stick(Some(Motion { down: [30, -40, -40], ..Motion::default() }));
/// assert_eq!([x, y], [fixed::Fx::ONE, fixed::Fx::ZERO]);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Tilt {
    /// The way down when the stick was centred; `None` until there has been a reading.
    center: Option<[i8; 3]>,
    dead_degrees: u8,
    range_degrees: u8,
}

impl Default for Tilt {
    /// A dead zone of 3 degrees and a full stick at 25.
    fn default() -> Self {
        Tilt::new(3, 25)
    }
}

impl Tilt {
    /// A stick that rests until the phone is tilted `dead_degrees` and is full over at `range_degrees`. Each side
    /// reaches 90 degrees at most.
    pub const fn new(dead_degrees: u8, range_degrees: u8) -> Tilt {
        Tilt {
            center: None,
            dead_degrees,
            range_degrees,
        }
    }

    /// Takes the way the phone is held now as the middle, as when play begins or the player asks. With no reading
    /// the next one that [`Tilt::stick`] sees is the middle.
    pub fn center(&mut self, motion: Option<Motion>) {
        self.center = motion.map(|m| m.down).filter(|down| *down != [0; 3]);
    }

    /// The stick, from -1 to 1 on each axis: x is positive with the right side down, y with the top tipped away from
    /// the player. It is centred with no reading, and the first reading centres a stick that has no middle yet.
    pub fn stick(&mut self, motion: Option<Motion>) -> [Fx; 2] {
        let Some(down) = motion.map(|m| m.down).filter(|down| *down != [0; 3]) else {
            return [Fx::ZERO; 2];
        };
        let middle = unit(*self.center.get_or_insert(down));
        let right = right_of(middle);
        let down = unit(down);
        [right, right.cross(middle)].map(|way| self.push(degrees_towards(down, way)))
    }

    /// How far over the stick is at `degrees`.
    fn push(&self, degrees: Fx) -> Fx {
        let [dead, range] =
            [self.dead_degrees, self.range_degrees].map(|v| Fx::from_int(i32::from(v)));
        let past = degrees.abs() - dead;
        let over = if past <= Fx::ZERO {
            Fx::ZERO
        } else if past >= range - dead {
            Fx::ONE
        } else {
            past.div(range - dead)
        };
        if degrees < Fx::ZERO { -over } else { over }
    }
}

fn unit(v: [i8; 3]) -> Vec3Fx {
    let [x, y, z] = v.map(|c| Fx::from_int(i32::from(c)));
    Vec3Fx::new(x, y, z).normalize_or_zero()
}

/// The player's right, level with the ground, for a phone whose way down is `middle`. A phone held on its side has
/// none, so there it is the edge that is right of the way down.
fn right_of(middle: Vec3Fx) -> Vec3Fx {
    let level = |side: Vec3Fx| side.sub(middle.scale(side.dot(middle)));
    let right = level(Vec3Fx::new(Fx::ONE, Fx::ZERO, Fx::ZERO));
    if right.length() > Fx::ratio(1, 4) {
        return right.normalize_or_zero();
    }
    let up = Fx::from_int(middle.x.signum());
    level(Vec3Fx::new(Fx::ZERO, up, Fx::ZERO)).normalize_or_zero()
}

/// How many degrees `down` leans towards `way`, from -90 to 90.
fn degrees_towards(down: Vec3Fx, way: Vec3Fx) -> Fx {
    let sine = down.dot(way).clamp(-Fx::ONE, Fx::ONE);
    let cosine = (Fx::ONE - sine.mul(sine)).max(Fx::ZERO).sqrt();
    Angle::atan2(sine, cosine).to_degrees_fx()
}

impl HashState for Tilt {
    fn hash(&self, h: &mut StateHasher) {
        h.write(&self.center);
        h.write(&self.dead_degrees);
        h.write(&self.range_degrees);
    }
}

/// Tells a shake from a knock: true on the tick a shake is recognised, then quiet for a while.
///
/// Every tick of being moved hard counts up and every other tick counts down more slowly, so moving back and forth
/// adds up, and setting the phone down or knocking it does not.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Shake {
    /// The least [`Motion::push`] that counts.
    strength: u8,
    strong_ticks: u16,
    rest_ticks: u16,
    count: u32,
    /// Ticks left of the rest after a shake.
    resting: u16,
}

impl Default for Shake {
    /// For 60 ticks a second: one and a half g for about a fifth of a second, told at most twice a second.
    fn default() -> Self {
        Shake::new(24, 8, 30)
    }
}

impl Shake {
    /// How many ticks being moved hard counts for, against one for a tick of not being.
    const WEIGHT: u32 = 3;

    /// A shake is about `strong_ticks` ticks at a push of at least `strength` (16 to one g), close together; the next
    /// is told no sooner than `rest_ticks` ticks later.
    pub const fn new(strength: u8, strong_ticks: u16, rest_ticks: u16) -> Shake {
        Shake {
            strength,
            strong_ticks,
            rest_ticks,
            count: 0,
            resting: 0,
        }
    }

    /// One tick: whether a shake was recognised on it. No reading is lying still.
    pub fn step(&mut self, motion: Option<Motion>) -> bool {
        if self.resting > 0 {
            self.resting -= 1;
            return false;
        }
        if motion.is_some_and(|m| m.push >= self.strength) {
            self.count += Self::WEIGHT;
        } else {
            self.count = self.count.saturating_sub(1);
        }
        let told = self.count > 0 && self.count >= Self::WEIGHT * u32::from(self.strong_ticks);
        if told {
            self.count = 0;
            self.resting = self.rest_ticks;
        }
        told
    }
}

impl HashState for Shake {
    fn hash(&self, h: &mut StateHasher) {
        h.write(&self.strength);
        h.write(&self.strong_ticks);
        h.write(&self.rest_ticks);
        h.write(&self.count);
        h.write(&self.resting);
    }
}
