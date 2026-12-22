//! Q2.30 canonical unit quaternions (`ONE_Q30 = 1 << 30`).

use crate::angle::Angle;
use crate::sat::Sat;
use crate::sqrt::isqrt_u128;
use crate::vec3::Vec3Fx;

/// A unit rotation quaternion in Q2.30 (`ONE_Q30 = 1 << 30`), always stored in the canonical
/// hemisphere (`w > 0`, or first non-zero `x, y, z > 0` when `w == 0`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct QuatFx {
    x: i32,
    y: i32,
    z: i32,
    w: i32,
}

impl Default for QuatFx {
    fn default() -> Self {
        Self::IDENTITY
    }
}

const fn is_canonical_sign(x: i32, y: i32, z: i32, w: i32) -> bool {
    !(w < 0 || (w == 0 && (x < 0 || (x == 0 && (y < 0 || (y == 0 && z < 0))))))
}

fn round_div_i128(num: i128, den: i128) -> i32 {
    let half = den / 2;
    let q = if num >= 0 {
        (num + half) / den
    } else {
        -((-num + half) / den)
    };
    q as i32
}

fn normalize_4_raw(mut x: i128, mut y: i128, mut z: i128, mut w: i128) -> Option<[i32; 4]> {
    let peak = x
        .unsigned_abs()
        .max(y.unsigned_abs())
        .max(z.unsigned_abs())
        .max(w.unsigned_abs());
    if peak == 0 {
        return None;
    }
    let top = 127 - peak.leading_zeros();
    if top < 59 {
        let s = 59 - top;
        (x, y, z, w) = (x << s, y << s, z << s, w << s);
    } else if top > 59 {
        let s = top - 59;
        (x, y, z, w) = (x >> s, y >> s, z >> s, w >> s);
    }
    let len_sq = [x, y, z, w]
        .into_iter()
        .map(|c| c.unsigned_abs().pow(2))
        .sum();
    let len = i128::from(isqrt_u128(len_sq));
    Some([
        round_div_i128(x << 30, len),
        round_div_i128(y << 30, len),
        round_div_i128(z << 30, len),
        round_div_i128(w << 30, len),
    ])
}

fn cross_q30(a: [i32; 3], b: [i32; 3]) -> (i128, i128, i128) {
    let [ax, ay, az] = a.map(i128::from);
    let [bx, by, bz] = b.map(i128::from);
    (ay * bz - az * by, az * bx - ax * bz, ax * by - ay * bx)
}

impl QuatFx {
    pub const ONE_Q30: i32 = 1 << 30;
    pub const IDENTITY: QuatFx = QuatFx {
        x: 0,
        y: 0,
        z: 0,
        w: Self::ONE_Q30,
    };

    pub const fn x_q30(self) -> i32 {
        self.x
    }

    pub const fn y_q30(self) -> i32 {
        self.y
    }

    pub const fn z_q30(self) -> i32 {
        self.z
    }

    pub const fn w_q30(self) -> i32 {
        self.w
    }

    pub const fn components_q30(self) -> [i32; 4] {
        [self.x, self.y, self.z, self.w]
    }

    pub(crate) fn from_q30_wide(x: i128, y: i128, z: i128, w: i128) -> QuatFx {
        let Some([mut qx, mut qy, mut qz, mut qw]) = normalize_4_raw(x, y, z, w) else {
            return Self::IDENTITY;
        };
        if !is_canonical_sign(qx, qy, qz, qw) {
            (qx, qy, qz, qw) = (-qx, -qy, -qz, -qw);
        }
        QuatFx {
            x: qx,
            y: qy,
            z: qz,
            w: qw,
        }
    }

    pub fn from_q30_normalized(x: i32, y: i32, z: i32, w: i32) -> QuatFx {
        Self::from_q30_wide(i128::from(x), i128::from(y), i128::from(z), i128::from(w))
    }

    /// Loads canonical Q2.30 components unchanged when within `1 << 40` of unit norm in Q4.60.
    pub fn from_q30_exact(c: [i32; 4]) -> Option<QuatFx> {
        let [x, y, z, w] = c;
        if !is_canonical_sign(x, y, z, w) {
            return None;
        }
        let norm_sq: i128 = c.into_iter().map(|v| i128::from(v).pow(2)).sum();
        ((norm_sq - (1i128 << 60)).abs() <= (1i128 << 40)).then_some(QuatFx { x, y, z, w })
    }

    pub fn from_axis_angle(axis: Vec3Fx, angle: Angle) -> QuatFx {
        let Some([ax, ay, az]) = axis.normalize_q30() else {
            return Self::IDENTITY;
        };
        let (s, c) = Angle(angle.0 >> 1).sin_cos();
        let s = i128::from(s.0);
        Self::from_q30_wide(
            i128::from(ax) * s,
            i128::from(ay) * s,
            i128::from(az) * s,
            i128::from(c.0) << 30,
        )
    }

    /// Intrinsic `Y` (yaw) then `X` (pitch) then `Z` (roll) Euler rotation.
    pub fn from_yaw_pitch_roll(yaw: Angle, pitch: Angle, roll: Angle) -> QuatFx {
        let (sy, cy) = Angle(yaw.0 >> 1).sin_cos();
        let (sx, cx) = Angle(pitch.0 >> 1).sin_cos();
        let (sz, cz) = Angle(roll.0 >> 1).sin_cos();
        let [sy, cy, sx, cx, sz, cz] = [sy, cy, sx, cx, sz, cz].map(|v| i128::from(v.0));
        Self::from_q30_wide(
            cy * sx * cz + sy * cx * sz,
            sy * cx * cz - cy * sx * sz,
            cy * cx * sz - sy * sx * cz,
            cy * cx * cz + sy * sx * sz,
        )
    }

    /// Rotation mapping local `-Z` forward to `forward` and local `+Y` toward `up`.
    pub fn look_rotation(forward: Vec3Fx, up: Vec3Fx) -> QuatFx {
        let f = forward.normalize_q30().unwrap_or([0, 0, -Self::ONE_Q30]);
        let candidates = [
            up.normalize_q30().unwrap_or([0, Self::ONE_Q30, 0]),
            [0, 0, Self::ONE_Q30],
            [Self::ONE_Q30, 0, 0],
        ];
        let mut right = [Self::ONE_Q30, 0, 0];
        for cand in candidates {
            let (rx, ry, rz) = cross_q30(f, cand);
            let len_sq =
                rx.unsigned_abs().pow(2) + ry.unsigned_abs().pow(2) + rz.unsigned_abs().pow(2);
            if len_sq > (1u128 << 96)
                && let Some([a, b, c, _]) = normalize_4_raw(rx, ry, rz, 0)
            {
                right = [a, b, c];
                break;
            }
        }
        let (ux, uy, uz) = cross_q30(right, f);
        let true_up =
            normalize_4_raw(ux, uy, uz, 0).map_or([0, Self::ONE_Q30, 0], |[a, b, c, _]| [a, b, c]);
        let [r00, r10, r20] = right.map(i128::from);
        let [r01, r11, r21] = true_up.map(i128::from);
        let [r02, r12, r22] = f.map(|v| -i128::from(v));
        let one = i128::from(Self::ONE_Q30);
        let tr = r00 + r11 + r22;
        if tr > 0 {
            Self::from_q30_wide(r21 - r12, r02 - r20, r10 - r01, one + tr)
        } else if r00 >= r11 && r00 >= r22 {
            Self::from_q30_wide(one + r00 - r11 - r22, r01 + r10, r02 + r20, r21 - r12)
        } else if r11 >= r22 {
            Self::from_q30_wide(r01 + r10, one + r11 - r00 - r22, r12 + r21, r02 - r20)
        } else {
            Self::from_q30_wide(r02 + r20, r12 + r21, one + r22 - r00 - r11, r10 - r01)
        }
    }

    pub const fn conjugate(self) -> QuatFx {
        let (mut x, mut y, mut z, w) = (-self.x, -self.y, -self.z, self.w);
        if !is_canonical_sign(x, y, z, w) {
            (x, y, z) = (-x, -y, -z);
        }
        QuatFx { x, y, z, w }
    }

    #[allow(clippy::should_implement_trait)]
    pub fn mul(self, rhs: QuatFx) -> QuatFx {
        let [x1, y1, z1, w1] = self.components_q30().map(i128::from);
        let [x2, y2, z2, w2] = rhs.components_q30().map(i128::from);
        Self::from_q30_wide(
            w1 * x2 + x1 * w2 + y1 * z2 - z1 * y2,
            w1 * y2 - x1 * z2 + y1 * w2 + z1 * x2,
            w1 * z2 + x1 * y2 - y1 * x2 + z1 * w2,
            w1 * w2 - x1 * x2 - y1 * y2 - z1 * z2,
        )
    }

    pub fn rotate(self, v: Vec3Fx) -> Vec3Fx {
        let [qx, qy, qz, qw] = self.components_q30().map(i128::from);
        let [vx, vy, vz] = [v.x.0, v.y.0, v.z.0].map(i128::from);
        let (tx, ty, tz) = (
            2 * (qy * vz - qz * vy),
            2 * (qz * vx - qx * vz),
            2 * (qx * vy - qy * vx),
        );
        let (cx, cy, cz) = (qy * tz - qz * ty, qz * tx - qx * tz, qx * ty - qy * tx);
        let mut sat = Sat::default();
        let finish = |raw: i128, s: &mut Sat| {
            let half = 1i128 << 59;
            s.narrow_wide(if raw >= 0 {
                (raw + half) >> 60
            } else {
                -((-raw + half) >> 60)
            })
        };
        Vec3Fx::new(
            finish((vx << 60) + qw * tx + cx, &mut sat),
            finish((vy << 60) + qw * ty + cy, &mut sat),
            finish((vz << 60) + qw * tz + cz, &mut sat),
        )
    }

    /// Dot product in Q2.30 (`ONE_Q30 = 1 << 30`).
    pub const fn dot_q30(self, rhs: QuatFx) -> i64 {
        let sum = self.x as i128 * rhs.x as i128
            + self.y as i128 * rhs.y as i128
            + self.z as i128 * rhs.z as i128
            + self.w as i128 * rhs.w as i128;
        let half = 1i128 << 29;
        let q = if sum >= 0 {
            (sum + half) >> 30
        } else {
            -((-sum + half) >> 30)
        };
        q as i64
    }
}
