//! Segment contact and cast kernels (shapes and maps contract, fixed rules 4 and 5).
//!
//! Both kernels work in the frame of the segment's first point, so adding the same integer vector
//! to the mover, the segment and its ghosts changes no time, depth or normal, and moves a contact
//! point by exactly that vector. The shape layer (relative to each anchor) and physics (relative
//! to the origin) therefore compute the same values.

use crate::{CastHit, Contact, Convex, Segment, cast, contact};
use fixed::{Fx, Vec2Fx};

/// The closed interval of raw coordinates a mover covers on one axis, grown by its motion.
fn span(low: Fx, high: Fx, motion: Fx) -> (i64, i64) {
    let motion = i64::from(motion.raw());
    (
        i64::from(low.raw()) + motion.min(0),
        i64::from(high.raw()) + motion.max(0),
    )
}

/// `p - origin`, or `None` when it leaves the Q16.16 range.
fn shift(p: Vec2Fx, origin: Vec2Fx) -> Option<Vec2Fx> {
    let axis = |v: Fx, o: Fx| i32::try_from(i64::from(v.raw()) - i64::from(o.raw())).ok();
    Some(Vec2Fx::new(
        Fx(axis(p.x, origin.x)?),
        Fx(axis(p.y, origin.y)?),
    ))
}

/// The mover and the segment in the frame of `segment.a`, or `None` when the mover's bounds,
/// swept by `delta`, cannot reach the segment. A relative coordinate past the Q16.16 range (which
/// no validated scene reaches) is also `None`.
fn relative(mover: &Convex, segment: &Segment, delta: Vec2Fx) -> Option<(Convex, Convex)> {
    let (min, max) = mover.bounds();
    let (x0, x1) = span(min.x, max.x, delta.x);
    let (y0, y1) = span(min.y, max.y, delta.y);
    let (a, b) = (segment.a, segment.b);
    let raw = |v: Fx| i64::from(v.raw());
    if x1 < raw(a.x.min(b.x))
        || x0 > raw(a.x.max(b.x))
        || y1 < raw(a.y.min(b.y))
        || y0 > raw(a.y.max(b.y))
    {
        return None;
    }
    let core = mover
        .core()
        .iter()
        .map(|&p| shift(p, a))
        .collect::<Option<Vec<_>>>()?;
    let end = shift(b, a)?;
    let line = if end == Vec2Fx::ZERO {
        vec![Vec2Fx::ZERO]
    } else {
        vec![Vec2Fx::ZERO, end]
    };
    Some((
        Convex::from_parts_unchecked(core, mover.radius()),
        Convex::from_parts_unchecked(line, Fx::ZERO),
    ))
}

/// The contact between a placed mover and a segment, with the normal pointing from the segment
/// toward the mover. `None` when they are apart; depth zero when they only touch.
///
/// A two-sided segment is a thin solid with round ends: near an endpoint the normal points from
/// that endpoint toward the mover's closest feature.
pub fn segment_contact(mover: &Convex, segment: &Segment) -> Option<Contact> {
    let (moved, line) = relative(mover, segment, Vec2Fx::ZERO)?;
    let hit = contact(&moved, &line)?;
    Some(Contact {
        point: hit.point.add(segment.a),
        ..hit
    })
}

/// Casts a mover along `delta` against a segment, with the rules of [`cast`]: endpoint hits count,
/// a start that only touches counts when the motion goes into or along the segment, a start that
/// overlaps it reports time zero with no normal, and a zero displacement is an overlap test.
pub fn segment_cast(mover: &Convex, segment: &Segment, delta: Vec2Fx) -> Option<CastHit> {
    let (moved, line) = relative(mover, segment, delta)?;
    cast(&moved, &line, delta)
}
