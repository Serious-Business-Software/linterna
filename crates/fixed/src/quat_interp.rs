//! Shortest-arc Q2.30 quaternion interpolation (`nlerp`, `slerp`, `angle_between`).

use crate::angle::Angle;
use crate::fx::Fx;
use crate::quat::QuatFx;
use crate::sqrt::isqrt_u64;

// Canonical inputs have squared norm at most 2^60 + 2^40.
// Cauchy-Schwarz bounds even the sum of absolute products by that.
fn dot_q60(a: [i32; 4], b: [i32; 4]) -> i64 {
    a.into_iter()
        .zip(b)
        .map(|(x, y)| i64::from(x) * i64::from(y))
        .sum()
}

fn cosine_q30(dot: i64) -> i32 {
    // The clamped dot has at most 61 bits. Rounding it to Q30
    // cannot exceed one, so both the square and remainder fit u64.
    let abs_dot = dot.unsigned_abs().min(1u64 << 60);
    ((abs_dot + (1 << 29)) >> 30) as i32
}

fn half_angle(cos_half_q30: i32) -> Angle {
    let cosine = cos_half_q30 as u64;
    let sin_half_q30 = isqrt_u64((1u64 << 60) - cosine * cosine) as i32;
    Angle(
        Angle::atan2(Fx(sin_half_q30), Fx(cos_half_q30))
            .0
            .min(Angle::QUARTER_TURN.0),
    )
}

impl QuatFx {
    /// Shortest-arc normalized linear interpolation with `t` clamped to `0..=Fx::ONE`.
    pub fn nlerp(self, to: QuatFx, t: Fx) -> QuatFx {
        let t = t.0.clamp(0, Fx::ONE.0);
        if t == 0 {
            return self;
        }
        if t == Fx::ONE.0 {
            return to;
        }
        let a = self.components_q30();
        let mut b = to.components_q30();
        if dot_q60(a, b) < 0 {
            b = b.map(|c| -c);
        }
        let w0 = i128::from(Fx::ONE.0 - t);
        let w1 = i128::from(t);
        QuatFx::from_q30_wide(
            w0 * i128::from(a[0]) + w1 * i128::from(b[0]),
            w0 * i128::from(a[1]) + w1 * i128::from(b[1]),
            w0 * i128::from(a[2]) + w1 * i128::from(b[2]),
            w0 * i128::from(a[3]) + w1 * i128::from(b[3]),
        )
    }

    /// Shortest-arc spherical linear interpolation with `t` clamped to `0..=Fx::ONE`.
    pub fn slerp(self, to: QuatFx, t: Fx) -> QuatFx {
        let t = t.0.clamp(0, Fx::ONE.0);
        if t == 0 {
            return self;
        }
        if t == Fx::ONE.0 {
            return to;
        }
        let a = self.components_q30();
        let mut b = to.components_q30();
        let dot = dot_q60(a, b);
        if dot < 0 {
            b = b.map(|c| -c);
        }
        // Nearby keys already use the linear blend. Decide before
        // computing the sine and atan2, retaining the original threshold.
        let cos_half_q30 = cosine_q30(dot);
        if cos_half_q30 > (1 << 30) - (1 << 18) {
            return self.nlerp(to, Fx(t));
        }
        let theta_half = half_angle(cos_half_q30);
        let t_theta =
            Angle(((u64::from(theta_half.0) * u64::from(t as u32) + (1 << 15)) >> 16) as u32);
        let one_minus_t_theta = theta_half.wrapping_sub(t_theta);
        let w0 = i128::from(one_minus_t_theta.sin().0);
        let w1 = i128::from(t_theta.sin().0);
        QuatFx::from_q30_wide(
            w0 * i128::from(a[0]) + w1 * i128::from(b[0]),
            w0 * i128::from(a[1]) + w1 * i128::from(b[1]),
            w0 * i128::from(a[2]) + w1 * i128::from(b[2]),
            w0 * i128::from(a[3]) + w1 * i128::from(b[3]),
        )
    }

    /// Unsigned shortest-arc angle between two orientations in `0..=Angle::HALF_TURN`.
    pub fn angle_between(self, other: QuatFx) -> Angle {
        let dot = dot_q60(self.components_q30(), other.components_q30());
        let theta_half = half_angle(cosine_q30(dot));
        Angle(theta_half.0 << 1)
    }
}

#[test]
fn narrow_half_angles_match_wide_rounding() {
    for c in [
        0i128,
        1,
        123456,
        (1 << 30) - (1 << 18),
        (1 << 30) - 1,
        1 << 30,
    ] {
        for offset in [0, (1 << 29) - 1, 1 << 29, (1 << 29) + 1, (1 << 30) - 1] {
            let dot = (c << 30) + offset;
            let cos = ((dot.min(1 << 60) + (1 << 29)) >> 30) as i32;
            let sin = ((1u128 << 60) - (cos as u128).pow(2)).isqrt() as i32;
            let theta = Angle(Angle::atan2(Fx(sin), Fx(cos)).0.min(Angle::QUARTER_TURN.0));
            assert_eq!(cosine_q30(dot as i64), cos);
            assert_eq!(cosine_q30(-dot as i64), cos);
            assert_eq!(half_angle(cos), theta);
        }
    }
}
