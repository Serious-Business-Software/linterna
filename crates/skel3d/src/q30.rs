//! Directions of length 1 as three whole numbers, `1 << 30` being 1. Finer than `Fx`, for what is turned a little each tick.

use fixed::{Angle, Fx, QuatFx, Vec3Fx, isqrt_u64};

pub(crate) type Dir = [i32; 3];
pub(crate) const ONE: i64 = 1 << 30;

pub(crate) fn dot(a: Dir, b: Dir) -> i64 {
    let sum: i64 = (0..3).map(|i| i64::from(a[i]) * i64::from(b[i])).sum();
    (sum + (1 << 29)) >> 30
}

pub(crate) fn cross(a: Dir, b: Dir) -> [i64; 3] {
    let at = |i: usize, j: usize| {
        let v = i64::from(a[i]) * i64::from(b[j]) - i64::from(a[j]) * i64::from(b[i]);
        (v + (1 << 29)) >> 30
    };
    [at(1, 2), at(2, 0), at(0, 1)]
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

pub(crate) fn rotate(q: QuatFx, d: Dir) -> Dir {
    // Halved, since a rounded 1 would leave the range of an `Fx`. The size of the unit does not matter to a rotation.
    let r = q.rotate(as_vec(d.map(|c| c >> 1)));
    [r.x, r.y, r.z].map(|c| c.0.clamp(-(1 << 29), 1 << 29) << 1)
}

/// For functions that take a direction of any length.
pub(crate) fn as_vec(d: Dir) -> Vec3Fx {
    Vec3Fx::new(Fx(d[0]), Fx(d[1]), Fx(d[2]))
}

/// Some direction square to `a`.
pub(crate) fn square_to(a: Dir) -> Dir {
    let least = (0..3)
        .min_by_key(|&i| a[i].unsigned_abs())
        .unwrap_or_default();
    let mut axis = [0; 3];
    axis[least] = ONE as i32;
    unit(cross(a, axis)).unwrap_or(axis)
}

/// The shortest turn that takes `a` to `b`.
pub(crate) fn turn_between(a: Dir, b: Dir) -> QuatFx {
    let c = cross(a, b).map(|c| c >> 1);
    let w = (ONE + dot(a, b)) >> 1;
    if w <= 4 {
        return QuatFx::from_axis_angle(as_vec(square_to(a)), Angle::HALF_TURN);
    }
    QuatFx::from_q30_normalized(c[0] as i32, c[1] as i32, c[2] as i32, w as i32)
}

/// The angle between them, up to half a turn.
pub(crate) fn angle(a: Dir, b: Dir) -> Angle {
    let across = isqrt_u64(cross(a, b).iter().map(|c| (c * c) as u64).sum());
    let along = dot(a, b).clamp(-ONE, ONE);
    let angle = Angle::atan2(Fx(across as i32), Fx(along as i32));
    // `atan2` may be off by a few units, which next to 0 is almost a full turn and next to half a turn is more than that.
    if angle <= Angle::HALF_TURN {
        angle
    } else if along > 0 {
        Angle::ZERO
    } else {
        Angle::HALF_TURN
    }
}

/// The part of `v` that is square to `axis`.
pub(crate) fn beside(v: Dir, axis: Dir) -> [i64; 3] {
    let along = dot(axis, v).clamp(-ONE, ONE);
    std::array::from_fn(|i| i64::from(v[i]) - ((i64::from(axis[i]) * along) >> 30))
}

/// The direction of that part. Nothing if `v` is within a degree of `axis`.
pub(crate) fn square_part(v: Dir, axis: Dir) -> Option<Dir> {
    let off = beside(v, axis);
    unit(off).filter(|_| off.iter().any(|c| c.abs() > ONE / 64))
}

/// The direction at `angle` from `center`, on the side of `toward`.
pub(crate) fn at_angle(center: Dir, toward: Dir, angle: Angle) -> Dir {
    let side = unit(beside(toward, center)).unwrap_or_else(|| square_to(center));
    let (sin, cos) = angle.sin_cos();
    let mixed = std::array::from_fn(|i| {
        i64::from(center[i]) * i64::from(cos.0) + i64::from(side[i]) * i64::from(sin.0)
    });
    unit(mixed).unwrap_or(center)
}

/// A turn of `angle`, in the units of [`Angle`] but signed, about `axis`.
pub(crate) fn about(axis: Dir, angle: i64) -> QuatFx {
    QuatFx::from_axis_angle(as_vec(axis), Angle(angle as u32))
}
