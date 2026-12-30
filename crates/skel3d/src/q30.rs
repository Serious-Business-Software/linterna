//! Directions of length 1 as three whole numbers, `1 << 30` being 1. Finer than `Fx`, for what is turned a little each tick.

use fixed::{Angle, Fx, QuatFx, Vec3Fx, isqrt_u64};

pub(crate) type Dir = [i32; 3];
pub(crate) const ONE: i64 = 1 << 30;

pub(crate) fn dot(a: Dir, b: Dir) -> i64 {
    let sum: i64 = (0..3).map(|i| i64::from(a[i]) * i64::from(b[i])).sum();
    (sum + (1 << 29)) >> 30
}

/// The same direction with length 1, or nothing for no direction at all.
pub(crate) fn unit(v: [i64; 3]) -> Option<Dir> {
    let peak = v.iter().map(|c| c.unsigned_abs()).max().unwrap_or(0);
    if peak == 0 {
        return None;
    }
    // Between 2^29 and 2^30, so that three squares fit in 64 bits and half of the digits are left.
    let top = 63 - peak.leading_zeros() as i32;
    let v = v.map(|c| {
        if top > 29 {
            c >> (top - 29)
        } else {
            c << (29 - top)
        }
    });
    let len = i64::from(isqrt_u64(v.iter().map(|c| (c * c) as u64).sum()));
    Some(v.map(|c| (((c << 30) + c.signum() * len / 2) / len) as i32))
}

pub(crate) fn of(v: Vec3Fx) -> Option<Dir> {
    unit([v.x, v.y, v.z].map(|c| i64::from(c.0)))
}

/// For functions that take a direction of any length.
pub(crate) fn as_vec(d: Dir) -> Vec3Fx {
    Vec3Fx::new(Fx(d[0]), Fx(d[1]), Fx(d[2]))
}

/// A turn of `angle`, in the units of [`Angle`] but signed, about `axis`.
pub(crate) fn about(axis: Dir, angle: i64) -> QuatFx {
    QuatFx::from_axis_angle(as_vec(axis), Angle(angle as u32))
}
