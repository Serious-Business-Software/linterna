//! A binary angle: a `u32` where 2^32 units make one full turn. One unit is 360/2^32 degrees
//! (about 0.000000084 degrees), and arithmetic wraps modulo one turn, so simulation math stays
//! integer. Positive rotation is counterclockwise.
use crate::{Fx, Vec2Fx};

/// An angle measured in 1/2^32 of a full turn. `0` points along positive x, a quarter turn points
/// along positive y, and values wrap so one full turn is the same as zero.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Angle(pub u32);

impl Angle {
    pub const ZERO: Angle = Angle(0);
    pub const QUARTER_TURN: Angle = Angle(1 << 30);
    pub const HALF_TURN: Angle = Angle(1 << 31);
    pub const THREE_QUARTER_TURNS: Angle = Angle(3 << 30);

    pub const fn from_bits(bits: u32) -> Angle {
        Angle(bits)
    }

    pub const fn bits(self) -> u32 {
        self.0
    }

    /// Adds two angles modulo one full turn.
    pub const fn wrapping_add(self, other: Angle) -> Angle {
        Angle(self.0.wrapping_add(other.0))
    }

    /// Subtracts two angles modulo one full turn.
    pub const fn wrapping_sub(self, other: Angle) -> Angle {
        Angle(self.0.wrapping_sub(other.0))
    }

    /// The opposite direction.
    pub const fn neg(self) -> Angle {
        Angle(0u32.wrapping_sub(self.0))
    }

    /// The signed turn from `self` to `to`, taking the shorter way around. The result lies in
    /// `-2^31..=2^31-1`, with `-2^31` for exactly half a turn (the tie goes clockwise).
    pub const fn shortest_delta(self, to: Angle) -> i64 {
        to.0.wrapping_sub(self.0) as i32 as i64
    }

    /// `degrees` (any integer, wrapped to one turn) as an angle, rounded to the nearest unit.
    pub const fn from_degrees(degrees: i32) -> Angle {
        let wrapped = degrees.rem_euclid(360) as u64;
        Angle((((wrapped << 32) + 180) / 360) as u32)
    }

    /// The sine. Quarter turns are exact; elsewhere the error is at most a few raw units.
    pub fn sin(self) -> Fx {
        let rem = self.0 & (QUARTER - 1);
        match self.0 / QUARTER {
            0 => quarter_sin(rem),
            1 => quarter_sin(QUARTER - rem),
            2 => -quarter_sin(rem),
            _ => -quarter_sin(QUARTER - rem),
        }
    }

    /// The cosine. Quarter turns are exact.
    pub fn cos(self) -> Fx {
        self.wrapping_add(Angle::QUARTER_TURN).sin()
    }

    /// The sine and the cosine, in that order.
    pub fn sin_cos(self) -> (Fx, Fx) {
        (self.sin(), self.cos())
    }

    /// The unit vector pointing this way: `(cos, sin)`.
    pub fn to_vec(self) -> Vec2Fx {
        Vec2Fx::new(self.cos(), self.sin())
    }
}

const QUARTER: u32 = 1 << 30;

/// `pi / 2` in Q16.16 raw units, rounded to nearest.
const HALF_PI: i64 = 102_944;

/// `sin(rem / QUARTER * pi / 2)` for `rem` in `0..=QUARTER`, from the Taylor series through `x^9`, in
/// integer arithmetic only (the same series as `physics` and `scene` use).
fn quarter_sin(rem: u32) -> Fx {
    if rem == 0 {
        return Fx::ZERO;
    }
    if rem == QUARTER {
        return Fx::ONE;
    }
    let x = (i64::from(rem) * HALF_PI) >> 30;
    let t = (x * x) >> 16;
    let t2 = (t * t) >> 16;
    let t3 = (t2 * t) >> 16;
    let t4 = (t3 * t) >> 16;
    let scale = i64::from(Fx::ONE.raw()) - t / 6 + t2 / 120 - t3 / 5040 + t4 / 362_880;
    Fx(((x * scale) >> 16) as i32)
}
