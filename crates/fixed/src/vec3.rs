//! A three-component fixed-point vector in right-handed `+X` right, `+Y` up, `-Z` forward space.

use crate::fx::Fx;
use crate::sat::Sat;
use crate::sqrt::isqrt_u128;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Vec3Fx {
    pub x: Fx,
    pub y: Fx,
    pub z: Fx,
}

impl Vec3Fx {
    pub const ZERO: Vec3Fx = Vec3Fx::splat(Fx::ZERO);
    pub const ONE: Vec3Fx = Vec3Fx::splat(Fx::ONE);
    pub const X: Vec3Fx = Vec3Fx::new(Fx::ONE, Fx::ZERO, Fx::ZERO);
    pub const Y: Vec3Fx = Vec3Fx::new(Fx::ZERO, Fx::ONE, Fx::ZERO);
    pub const Z: Vec3Fx = Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::ONE);
    pub const NEG_Z: Vec3Fx = Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::ONE.neg());

    pub const fn new(x: Fx, y: Fx, z: Fx) -> Vec3Fx {
        Vec3Fx { x, y, z }
    }

    pub const fn splat(v: Fx) -> Vec3Fx {
        Vec3Fx { x: v, y: v, z: v }
    }

    pub const fn add(self, o: Vec3Fx) -> Vec3Fx {
        Vec3Fx {
            x: self.x.add(o.x),
            y: self.y.add(o.y),
            z: self.z.add(o.z),
        }
    }

    pub const fn sub(self, o: Vec3Fx) -> Vec3Fx {
        Vec3Fx {
            x: self.x.sub(o.x),
            y: self.y.sub(o.y),
            z: self.z.sub(o.z),
        }
    }

    pub const fn neg(self) -> Vec3Fx {
        Vec3Fx {
            x: self.x.neg(),
            y: self.y.neg(),
            z: self.z.neg(),
        }
    }

    pub const fn scale(self, s: Fx) -> Vec3Fx {
        Vec3Fx {
            x: self.x.mul(s),
            y: self.y.mul(s),
            z: self.z.mul(s),
        }
    }

    pub fn add_sat(self, o: Vec3Fx) -> Vec3Fx {
        Vec3Fx {
            x: self.x.add_sat(o.x),
            y: self.y.add_sat(o.y),
            z: self.z.add_sat(o.z),
        }
    }

    pub fn sub_sat(self, o: Vec3Fx) -> Vec3Fx {
        Vec3Fx {
            x: self.x.sub_sat(o.x),
            y: self.y.sub_sat(o.y),
            z: self.z.sub_sat(o.z),
        }
    }

    pub fn scale_sat(self, s: Fx) -> Vec3Fx {
        Vec3Fx {
            x: self.x.mul_sat(s),
            y: self.y.mul_sat(s),
            z: self.z.mul_sat(s),
        }
    }

    /// Exact dot product in raw Q32.32 units (`x * x' + y * y' + z * z'`).
    pub const fn dot_wide(self, o: Vec3Fx) -> i128 {
        self.x.0 as i128 * o.x.0 as i128
            + self.y.0 as i128 * o.y.0 as i128
            + self.z.0 as i128 * o.z.0 as i128
    }

    /// Dot product `x * x' + y * y' + z * z'`, flooring like `Fx::mul` and wrapping to 32 bits.
    pub const fn dot(self, o: Vec3Fx) -> Fx {
        Fx((self.dot_wide(o) >> 16) as i32)
    }

    /// Right-handed cross product, saturating components to `Fx` range.
    pub fn cross(self, o: Vec3Fx) -> Vec3Fx {
        self.cross_c(o, &mut Sat::default())
    }

    /// [`Vec3Fx::cross`], counting clamps in `sat`.
    pub fn cross_c(self, o: Vec3Fx, sat: &mut Sat) -> Vec3Fx {
        let ax = i128::from(self.x.0);
        let ay = i128::from(self.y.0);
        let az = i128::from(self.z.0);
        let bx = i128::from(o.x.0);
        let by = i128::from(o.y.0);
        let bz = i128::from(o.z.0);
        Vec3Fx {
            x: sat.narrow_wide((ay * bz - az * by) >> 16),
            y: sat.narrow_wide((az * bx - ax * bz) >> 16),
            z: sat.narrow_wide((ax * by - ay * bx) >> 16),
        }
    }

    /// Squared length in raw Q32.32 units (`x*x + y*y + z*z` on raw values).
    pub const fn length_sq_raw(self) -> u128 {
        let x = (self.x.0 as i64).unsigned_abs() as u128;
        let y = (self.y.0 as i64).unsigned_abs() as u128;
        let z = (self.z.0 as i64).unsigned_abs() as u128;
        x * x + y * y + z * z
    }

    /// Length in raw Q16.16 units.
    pub fn length_raw(self) -> u64 {
        isqrt_u128(self.length_sq_raw())
    }

    /// The length as a fixed-point number, saturating at `Fx(i32::MAX)`.
    pub fn length(self) -> Fx {
        Fx(self.length_raw().min(i32::MAX as u64) as i32)
    }

    /// Unit vector in the same direction, or `ZERO` for a zero vector.
    pub fn normalize_or_zero(self) -> Vec3Fx {
        let len = i128::from(self.length_raw());
        if len == 0 {
            return Vec3Fx::ZERO;
        }
        let n = |c: Fx| Fx(((i128::from(c.0) << 16) / len) as i32);
        Vec3Fx {
            x: n(self.x),
            y: n(self.y),
            z: n(self.z),
        }
    }

    /// Unit vector in Q2.30 (`1 << 30` = 1.0), or `None` for the zero vector.
    pub fn normalize_q30(self) -> Option<[i32; 3]> {
        let sx = i128::from(self.x.0) << 30;
        let sy = i128::from(self.y.0) << 30;
        let sz = i128::from(self.z.0) << 30;
        let len_sq = sx.unsigned_abs().pow(2) + sy.unsigned_abs().pow(2) + sz.unsigned_abs().pow(2);
        let len = isqrt_u128(len_sq);
        if len == 0 {
            return None;
        }
        let len_i = i128::from(len);
        let half = len_i / 2;
        let n = |c: i128| -> i32 {
            let num = c << 30;
            let q = if num >= 0 {
                (num + half) / len_i
            } else {
                -((-num + half) / len_i)
            };
            q as i32
        };
        Some([n(sx), n(sy), n(sz)])
    }
}
