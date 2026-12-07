//! A two-component fixed-point vector.

use crate::fx::Fx;
use crate::sqrt::isqrt_u64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Vec2Fx {
    pub x: Fx,
    pub y: Fx,
}

impl Vec2Fx {
    pub const ZERO: Vec2Fx = Vec2Fx {
        x: Fx::ZERO,
        y: Fx::ZERO,
    };

    pub const fn new(x: Fx, y: Fx) -> Vec2Fx {
        Vec2Fx { x, y }
    }

    pub const fn add(self, o: Vec2Fx) -> Vec2Fx {
        Vec2Fx {
            x: self.x.add(o.x),
            y: self.y.add(o.y),
        }
    }

    pub const fn sub(self, o: Vec2Fx) -> Vec2Fx {
        Vec2Fx {
            x: self.x.sub(o.x),
            y: self.y.sub(o.y),
        }
    }

    pub const fn scale(self, s: Fx) -> Vec2Fx {
        Vec2Fx {
            x: self.x.mul(s),
            y: self.y.mul(s),
        }
    }

    /// Squared length in raw Q32.32 units (`x*x + y*y` on raw values).
    pub const fn length_sq_raw(self) -> u64 {
        let x = self.x.0 as i64;
        let y = self.y.0 as i64;
        (x * x).wrapping_add(y * y) as u64
    }

    /// The dot product `x * x' + y * y'`, flooring like `Fx::mul` and wrapping to 32 bits.
    pub const fn dot(self, o: Vec2Fx) -> Fx {
        let sum = self.x.0 as i64 * o.x.0 as i64 + self.y.0 as i64 * o.y.0 as i64;
        Fx((sum >> 16) as i32)
    }

    /// The length as a fixed-point number (saturating at the largest `Fx`), for comparing with distances:
    /// `gap.length() < Fx::ONE`.
    pub fn length(self) -> Fx {
        Fx(self.length_raw().min(i32::MAX as u32) as i32)
    }

    /// Length in raw Q16.16 units.
    pub fn length_raw(self) -> u32 {
        isqrt_u64(self.length_sq_raw())
    }

    /// Unit vector in the same direction, or `ZERO` for a zero vector.
    pub fn normalize_or_zero(self) -> Vec2Fx {
        let len = self.length_raw() as i64;
        if len == 0 {
            return Vec2Fx::ZERO;
        }
        let n = |c: Fx| Fx((((c.0 as i64) << 16) / len) as i32);
        Vec2Fx {
            x: n(self.x),
            y: n(self.y),
        }
    }
}
