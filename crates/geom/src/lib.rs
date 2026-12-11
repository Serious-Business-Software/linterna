//! Fixed-point 2D geometry kernels shared by physics, the shape layer, navigation and drawing.
//!
//! Everything here is integer arithmetic on `fixed` values, so every target computes the same bits.
#![forbid(unsafe_code)]

mod cast;
mod collide;
mod ring;

pub use cast::{CAST_STEP_BUDGET, CastHit, cast};
pub use collide::{Contact, Convex, contact};
use fixed::Vec2Fx;
pub use ring::{RingSide, point_in_ring, ring_area2, ring_is_simple};

/// Solver and predicate helpers: public for `physics` and `world`, not part of the supported API.
#[doc(hidden)]
pub mod raw {
    pub use crate::collide::{
        ContactManifold, ContactPoint, closest_features, contact_manifold, cores_meet, dot_raw,
        length, radii, unit,
    };
    pub use crate::ring::{on_segment, orient, segments_meet};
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
