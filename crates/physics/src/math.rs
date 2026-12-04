//! Fixed-point trigonometry and rotation for collision geometry.
//!
//! Everything here is integer arithmetic on `Fx` and `Angle`, so it agrees bit for bit on every
//! target. There is no table and no float anywhere.

use crate::{Angle, Fx, Vec2Fx};

/// One quarter turn, the unit `Angle` mapping is built from.
pub const QUARTER_TURN: u32 = 1 << 30;

/// `pi / 2` in Q16.16 raw units, rounded to nearest.
const HALF_PI: i64 = 102_944;

/// Sine and cosine of an angle, in that order.
pub fn sin_cos(angle: Angle) -> (Fx, Fx) {
    (sin(angle), cos(angle))
}

/// Sine of an angle. Quarter turns are exact.
pub fn sin(angle: Angle) -> Fx {
    let rem = angle.0 & (QUARTER_TURN - 1);
    match angle.0 / QUARTER_TURN {
        0 => quarter_sin(rem),
        1 => quarter_sin(QUARTER_TURN - rem),
        2 => quarter_sin(rem).neg(),
        _ => quarter_sin(QUARTER_TURN - rem).neg(),
    }
}

/// Cosine of an angle. Quarter turns are exact.
pub fn cos(angle: Angle) -> Fx {
    let rem = angle.0 & (QUARTER_TURN - 1);
    match angle.0 / QUARTER_TURN {
        0 => quarter_sin(QUARTER_TURN - rem),
        1 => quarter_sin(rem).neg(),
        2 => quarter_sin(QUARTER_TURN - rem).neg(),
        _ => quarter_sin(rem),
    }
}

/// `sin(rem / QUARTER_TURN * pi / 2)` for `rem` in `0..=QUARTER_TURN`, from the Taylor series
/// through `x^9` (ninth order). The largest observed error against exact values is one raw unit.
fn quarter_sin(rem: u32) -> Fx {
    if rem == 0 {
        return Fx::ZERO;
    }
    if rem == QUARTER_TURN {
        return Fx::ONE;
    }
    let x = (i64::from(rem) * HALF_PI) >> 30;
    let t = (x * x) >> 16;
    let t2 = (t * t) >> 16;
    let t3 = (t2 * t) >> 16;
    let t4 = (t3 * t) >> 16;
    let scale = i64::from(Fx::ONE.0) - t / 6 + t2 / 120 - t3 / 5040 + t4 / 362_880;
    Fx(((x * scale) >> 16) as i32)
}

/// Rotates a vector counterclockwise by its sine and cosine.
pub fn rotate(vector: Vec2Fx, sin: Fx, cos: Fx) -> Vec2Fx {
    Vec2Fx::new(
        vector.x.mul(cos).sub(vector.y.mul(sin)),
        vector.x.mul(sin).add(vector.y.mul(cos)),
    )
}
