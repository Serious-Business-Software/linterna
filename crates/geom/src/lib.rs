//! Fixed-point 2D geometry kernels shared by physics, the shape layer, navigation and drawing.
//!
//! Everything here is integer arithmetic on `fixed` values, so every target computes the same bits.
#![forbid(unsafe_code)]

mod cast;
mod clip;
mod collide;
mod merge;
pub mod poly;
mod repair;
mod ring;
mod segment;
mod split;
mod subtract;
mod wide;

pub use cast::{CAST_STEP_BUDGET, CastHit, cast};
pub use clip::clip_polyline;
pub use collide::{Contact, Convex, contact};
use fixed::{Fx, Vec2Fx};
pub use merge::merge_shared_edges;
pub use poly::{Triangulation, triangulate, triangulate_simple};
pub use repair::{RepairReport, repair, repair_with_report};
pub use ring::{RingSide, point_in_ring, ring_area2, ring_is_simple};
pub use segment::{chain_segments, front_normal, segment_cast, segment_contact};
pub use split::split_convex_polygon;
pub use subtract::{Polygon, subtract_convex};
pub use wide::mul_round_div;

/// Solver and predicate helpers: public for `physics` and `world`, not part of the supported API.
#[doc(hidden)]
pub mod raw {
    pub use crate::collide::{
        ContactManifold, ContactPoint, closest_features, contact_manifold, cores_meet, dot_raw,
        length, radii, segment_manifold, unit,
    };
    pub use crate::ring::{on_segment, orient, segments_meet};
    pub use crate::split::repair_convex;
}

/// Why a geometry kernel refused its input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GeomError {
    TooFewPoints,
    NotConvex,
    NotSimple,
    Degenerate,
    HoleOutside,
    SelfIntersecting,
    OutOfRange,
    TooManyPoints,
}

impl std::fmt::Display for GeomError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(self, f)
    }
}

impl std::error::Error for GeomError {}

/// `n / d` rounded to the nearest integer, exact halves toward negative infinity (fixed rule 1 of
/// the shapes and maps contract): `(2n + d - 1).div_euclid(2d)` in checked `i128`.
///
/// `d` must be positive; `d <= 0` and any overflow are `OutOfRange`. A caller whose denominator
/// may be negative negates both values first.
pub fn round_div(numerator: i128, denominator: i128) -> Result<i128, GeomError> {
    if denominator <= 0 {
        return Err(GeomError::OutOfRange);
    }
    let twice = numerator.checked_mul(2).ok_or(GeomError::OutOfRange)?;
    let top = twice
        .checked_add(denominator - 1)
        .ok_or(GeomError::OutOfRange)?;
    let bottom = denominator.checked_mul(2).ok_or(GeomError::OutOfRange)?;
    Ok(top.div_euclid(bottom))
}

/// The smallest `s` with `s * s >= v`.
fn ceil_sqrt(v: u128) -> u128 {
    let (mut low, mut high) = (0u128, 1u128 << 64);
    while low < high {
        let mid = (low + high) / 2;
        if mid.checked_mul(mid).is_some_and(|sq| sq >= v) {
            high = mid;
        } else {
            low = mid + 1;
        }
    }
    low
}

/// The interior points of the canonical subdivision of `a -> b` (fixed rule 2): the fewest equal
/// parts `n` with `|b - a| <= n * max_len`, tested exactly, and the points
/// `a + round_div(k * (b - a), n)` per axis for `0 < k < n`. Empty when one part suffices, and
/// the reverse of `subdivide(b, a, max_len)`. A non-positive `max_len` is `OutOfRange`.
pub fn subdivide(a: Vec2Fx, b: Vec2Fx, max_len: Fx) -> Result<Vec<Vec2Fx>, GeomError> {
    if max_len.raw() <= 0 {
        return Err(GeomError::OutOfRange);
    }
    let d = [
        i128::from(b.x.raw()) - i128::from(a.x.raw()),
        i128::from(b.y.raw()) - i128::from(a.y.raw()),
    ];
    let length = ceil_sqrt((d[0] * d[0] + d[1] * d[1]) as u128) as i128;
    let max = i128::from(max_len.raw());
    let n = (length + max - 1) / max;
    let start = [i128::from(a.x.raw()), i128::from(a.y.raw())];
    (1..n.max(1))
        .map(|k| {
            let axis = |i: usize| -> Result<Fx, GeomError> {
                let v = start[i] + round_div(k * d[i], n)?;
                Ok(Fx(i32::try_from(v).map_err(|_| GeomError::OutOfRange)?))
            };
            Ok(Vec2Fx::new(axis(0)?, axis(1)?))
        })
        .collect()
}

/// Which side of a segment collides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sidedness {
    /// Both sides, with round ends.
    Two,
    /// Only the front, to the right of `a -> b`.
    One,
}

/// A segment from `a` to `b` with optional ghost vertices before `a` and after `b`, which smooth
/// one-sided seams.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Segment {
    pub a: Vec2Fx,
    pub b: Vec2Fx,
    pub ghost: [Option<Vec2Fx>; 2],
    pub sided: Sidedness,
}
