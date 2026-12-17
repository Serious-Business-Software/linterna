//! Integer arctangent (CORDIC) and the angle conversions built on it (skeletal animation contract, `fixed` seam).

use crate::angle::Angle;
use crate::fx::Fx;
use crate::sat::Sat;
use crate::sqrt::isqrt_u64;

/// `round(atan(2^-i) / (2 * pi) * 2^32)` for `i` in `0..32`: the angle of each CORDIC step in units of a turn.
/// Computed offline with mpmath at 80 significant digits; integer constants, so nothing here uses a float.
#[rustfmt::skip]
const ATAN: [u32; 32] = [
    536_870_912, 316_933_406, 167_458_907, 85_004_756, 42_667_331, 21_354_465, 10_679_838, 5_340_245,
    2_670_163, 1_335_087, 667_544, 333_772, 166_886, 83_443, 41_722, 20_861,
    10_430, 5_215, 2_608, 1_304, 652, 326, 163, 81,
    41, 20, 10, 5, 3, 1, 1, 0,
];

/// One degree as raw `Fx` (65536) times 360: the raw degrees in a full turn.
const RAW_DEGREES_PER_TURN: i128 = 360 * 65536;

impl Angle {
    /// The angle of `(x, y)`, within 2^12 units of a turn of the exact angle; `(0, 0)` gives 0 and the axes are
    /// exact. Integer CORDIC over `i64` with 32 iterations.
    pub fn atan2(y: Fx, x: Fx) -> Angle {
        match (x.0, y.0) {
            (0, 0) => return Angle::ZERO,
            (_, 0) => {
                return if x.0 > 0 {
                    Angle::ZERO
                } else {
                    Angle::HALF_TURN
                };
            }
            (0, _) => {
                return if y.0 > 0 {
                    Angle::QUARTER_TURN
                } else {
                    Angle::THREE_QUARTER_TURNS
                };
            }
            _ => {}
        }
        let (mut x, mut y) = (i64::from(x.0), i64::from(y.0));
        // Bring the larger magnitude to [2^59, 2^60) so the shifts keep 28 or more significant bits and the CORDIC
        // gain (about 1.65) cannot overflow.
        let top = 63 - x.unsigned_abs().max(y.unsigned_abs()).leading_zeros();
        x <<= 59 - top;
        y <<= 59 - top;
        let mut angle: u32 = 0;
        if x < 0 {
            (x, y) = (-x, -y);
            angle = Angle::HALF_TURN.0;
        }
        for (i, step) in ATAN.iter().enumerate() {
            let (dx, dy) = (y >> i, x >> i);
            if y > 0 {
                (x, y) = (x + dx, y - dy);
                angle = angle.wrapping_add(*step);
            } else {
                (x, y) = (x - dx, y + dy);
                angle = angle.wrapping_sub(*step);
            }
        }
        Angle(angle)
    }

    /// Degrees as `Fx` (signed, any size, wrapped to one turn), rounded to the nearest unit of a turn.
    pub fn from_degrees_fx(degrees: Fx) -> Angle {
        let n = i128::from(degrees.0) << 32;
        let units = (2 * n + RAW_DEGREES_PER_TURN).div_euclid(2 * RAW_DEGREES_PER_TURN);
        Angle(units.rem_euclid(1 << 32) as u32)
    }

    /// Degrees as `Fx` in (-180, 180], rounded to nearest, ties to even.
    pub fn to_degrees_fx(self) -> Fx {
        let signed = match self.0 as i32 {
            i32::MIN => 1i128 << 31,
            s => i128::from(s),
        };
        let n = signed * RAW_DEGREES_PER_TURN;
        let (q, r) = (n.div_euclid(1 << 32), n.rem_euclid(1 << 32));
        let round_up = r > 1 << 31 || (r == 1 << 31 && q % 2 != 0);
        Fx((q + i128::from(round_up)) as i32)
    }
}

impl Fx {
    /// The angle whose cosine is `self`, clamped to [-1, 1] first: `Angle::atan2(sqrt(1 - x*x), x)`.
    pub fn acos_angle(self) -> Angle {
        let x = self.0.clamp(-Fx::ONE.0, Fx::ONE.0);
        let sq = (i64::from(x) * i64::from(x)) >> 16;
        let s = Fx((i64::from(Fx::ONE.0) - sq) as i32).sqrt();
        Angle::atan2(s, Fx(x))
    }
}

impl crate::affine::Affine {
    /// The angle of the first column, `atan2(c, a)`.
    pub fn rotation(self) -> Angle {
        Angle::atan2(self.c, self.a)
    }

    /// `(|first column|, det / |first column|)`: a reflection puts its sign on y, so
    /// `from_parts(t, rotation(), scale(), [0, 0])` rebuilds any unsheared matrix. `(0, 0)` for a zero first column.
    pub fn scale(self) -> crate::vec2::Vec2Fx {
        self.scale_c(&mut Sat::default())
    }

    /// [`Affine::scale`](crate::affine::Affine::scale), counting clamps in `sat`.
    pub fn scale_c(self, sat: &mut Sat) -> crate::vec2::Vec2Fx {
        let (a, c) = (i64::from(self.a.0), i64::from(self.c.0));
        let len = i64::from(isqrt_u64(a.unsigned_abs().pow(2) + c.unsigned_abs().pow(2)));
        if len == 0 {
            return crate::vec2::Vec2Fx::ZERO;
        }
        let sx = sat.narrow(len);
        let sy = sat.narrow_wide(crate::sat::floor_div(
            i128::from(self.det_raw()),
            i128::from(len),
        ));
        crate::vec2::Vec2Fx::new(sx, sy)
    }
}
