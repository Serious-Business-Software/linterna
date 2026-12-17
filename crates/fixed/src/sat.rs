//! Saturating `Fx` arithmetic for code that must never wrap (skeletal animation contract, rule 7). Every operation
//! computes in `i64` and clamps to `Fx`'s range when it narrows. The counted forms (`*_c`) add one to a [`Sat`]
//! counter per clamp, so a caller can report how often its numbers left the range.

use crate::fx::Fx;

/// A saturation counter: how many results were clamped to `Fx`'s range.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sat(pub u32);

impl Sat {
    /// Narrows `v` (raw Q16.16 in an `i64`) to an `Fx`, clamping and counting when it is out of range.
    pub fn narrow(&mut self, v: i64) -> Fx {
        if v > i64::from(i32::MAX) {
            self.0 = self.0.saturating_add(1);
            Fx(i32::MAX)
        } else if v < i64::from(i32::MIN) {
            self.0 = self.0.saturating_add(1);
            Fx(i32::MIN)
        } else {
            Fx(v as i32)
        }
    }

    /// Like [`Sat::narrow`] for an `i128` intermediate.
    pub fn narrow_wide(&mut self, v: i128) -> Fx {
        let clamped = v.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64;
        if i128::from(clamped) != v {
            self.0 = self.0.saturating_add(1);
        }
        self.narrow(clamped)
    }
}

/// `n / d` rounded toward negative infinity. `d` is not 0.
pub(crate) fn floor_div(n: i128, d: i128) -> i128 {
    let q = n / d;
    if n % d != 0 && ((n < 0) != (d < 0)) {
        q - 1
    } else {
        q
    }
}

impl Fx {
    /// `self + o`, clamped to the range instead of wrapping.
    pub fn add_sat(self, o: Fx) -> Fx {
        self.add_sat_c(o, &mut Sat::default())
    }

    /// `self - o`, clamped to the range instead of wrapping.
    pub fn sub_sat(self, o: Fx) -> Fx {
        self.sub_sat_c(o, &mut Sat::default())
    }

    /// `self * o`, flooring the fraction like `*`, then clamped to the range.
    pub fn mul_sat(self, o: Fx) -> Fx {
        self.mul_sat_c(o, &mut Sat::default())
    }

    /// `self / o`, flooring, then clamped to the range. Division by zero gives the largest value with the sign of
    /// `self` (and 0 for 0 / 0), and counts as a saturation.
    pub fn div_sat(self, o: Fx) -> Fx {
        self.div_sat_c(o, &mut Sat::default())
    }

    /// [`Fx::add_sat`], counting a clamp in `sat`.
    pub fn add_sat_c(self, o: Fx, sat: &mut Sat) -> Fx {
        sat.narrow(i64::from(self.0) + i64::from(o.0))
    }

    /// [`Fx::sub_sat`], counting a clamp in `sat`.
    pub fn sub_sat_c(self, o: Fx, sat: &mut Sat) -> Fx {
        sat.narrow(i64::from(self.0) - i64::from(o.0))
    }

    /// [`Fx::mul_sat`], counting a clamp in `sat`.
    pub fn mul_sat_c(self, o: Fx, sat: &mut Sat) -> Fx {
        sat.narrow((i64::from(self.0) * i64::from(o.0)) >> 16)
    }

    /// [`Fx::div_sat`], counting a clamp (or a division by zero) in `sat`.
    pub fn div_sat_c(self, o: Fx, sat: &mut Sat) -> Fx {
        if o.0 == 0 {
            if self.0 == 0 {
                return Fx::ZERO;
            }
            sat.0 = sat.0.saturating_add(1);
            return if self.0 > 0 {
                Fx(i32::MAX)
            } else {
                Fx(i32::MIN)
            };
        }
        let q = floor_div(i128::from(self.0) << 16, i128::from(o.0));
        sat.narrow_wide(q)
    }
}
