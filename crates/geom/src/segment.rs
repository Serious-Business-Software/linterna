//! Segment contact and cast kernels (shapes and maps contract, fixed rules 4 and 5).
//!
//! Both kernels work in the frame of the segment's first point, so adding the same integer vector
//! to the mover, the segment and its ghosts changes no time, depth or normal, and moves a contact
//! point by exactly that vector. The shape layer (relative to each anchor) and physics (relative
//! to the origin) therefore compute the same values.

use crate::collide::{closest_features, cores_meet};
use crate::{CastHit, Contact, Convex, Segment, Sidedness, cast, contact, round_div};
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

/// The unit normal of the front of `a -> b` (its right side), each axis rounded by fixed rule 1.
/// Zero for a zero-length segment.
pub fn front_normal(a: Vec2Fx, b: Vec2Fx) -> Vec2Fx {
    let e = [wide(b)[0] - wide(a)[0], wide(b)[1] - wide(a)[1]];
    let length = i128::from(fixed::isqrt_u64((e[0] * e[0] + e[1] * e[1]) as u64));
    let axis = |v: i128| {
        round_div(v << 16, length)
            .ok()
            .and_then(|r| i32::try_from(r).ok())
            .map_or(Fx::ZERO, Fx)
    };
    Vec2Fx::new(axis(e[1]), axis(-e[0]))
}

type Wide = [i128; 2];

fn wide(v: Vec2Fx) -> Wide {
    [i128::from(v.x.raw()), i128::from(v.y.raw())]
}

fn dot(a: Wide, b: Wide) -> i128 {
    a[0] * b[0] + a[1] * b[1]
}

fn cross(a: Wide, b: Wide) -> i128 {
    a[0] * b[1] - a[1] * b[0]
}

/// The right perpendicular of `e`, pointing to the front of a segment along `e`.
fn perp(e: Wide) -> Wide {
    [e[1], -e[0]]
}

/// The segment feature closest to the mover, in the segment's frame (`a` at the origin).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Feature {
    Interior,
    Start,
    End,
}

/// The closest feature and, when the cores are apart, the exact direction from it to the mover.
/// When the cores meet, the deepest core vertices along the front decide: interior if any of them
/// lies strictly beside the segment, otherwise the end the first of them is past.
fn classify(core: &[Vec2Fx], end: Vec2Fx) -> (Feature, Option<Wide>) {
    let line = [Vec2Fx::ZERO, end];
    let e = wide(end);
    if !cores_meet(core, &line) {
        let (p, q, _) = closest_features(core, &line);
        let feature = match q {
            q if q == Vec2Fx::ZERO => Feature::Start,
            q if q == end => Feature::End,
            _ => Feature::Interior,
        };
        return (
            feature,
            Some([wide(p)[0] - wide(q)[0], wide(p)[1] - wide(q)[1]]),
        );
    }
    let height = |v: &&Vec2Fx| dot(wide(**v), perp(e));
    let low = core.iter().map(|v| height(&v)).min().unwrap_or(0);
    let mut deepest = core.iter().filter(|v| height(v) == low);
    let along = |v: &Vec2Fx| dot(wide(*v), e);
    let feature = if deepest
        .clone()
        .any(|v| 0 < along(v) && along(v) < dot(e, e))
    {
        Feature::Interior
    } else if deepest.next().is_none_or(|v| along(v) <= 0) {
        Feature::Start
    } else {
        Feature::End
    };
    (feature, None)
}

/// What a one-sided segment reports for a contact found at `feature` with direction `d`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Verdict {
    Face,
    Keep,
    Nothing,
}

/// The corner rule (fixed rule 5): the face normal for an interior feature or at a flat or concave
/// corner; at a convex corner the round normal only inside the closed cone of the two face
/// normals; at an end without a ghost the round normal only when it points to the front.
fn verdict(feature: Feature, d: Wide, end: Vec2Fx, ghost: [Option<Vec2Fx>; 2]) -> Verdict {
    let e = wide(end);
    let corner = match (feature, ghost) {
        (Feature::Interior, _) => return Verdict::Face,
        (Feature::Start, [Some(g), _]) => {
            let before = [-wide(g)[0], -wide(g)[1]];
            (cross(before, e), perp(before), perp(e))
        }
        (Feature::End, [_, Some(g)]) => {
            let after = [wide(g)[0] - e[0], wide(g)[1] - e[1]];
            (cross(e, after), perp(e), perp(after))
        }
        _ if dot(d, perp(e)) > 0 => return Verdict::Keep,
        _ => return Verdict::Nothing,
    };
    match corner {
        (turn, first, second) if turn > 0 => {
            if cross(first, d) >= 0 && cross(d, second) >= 0 {
                Verdict::Keep
            } else {
                Verdict::Nothing
            }
        }
        _ => Verdict::Face,
    }
}

/// The relative mover, the far end of the segment and its ghosts for a one-sided segment, or
/// `None` for a two-sided or zero-length one.
fn one_sided(segment: &Segment, line: &Convex) -> Option<(Vec2Fx, [Option<Vec2Fx>; 2])> {
    if segment.sided == Sidedness::Two || line.core().len() < 2 {
        return None;
    }
    let ghost = segment.ghost.map(|g| g.and_then(|g| shift(g, segment.a)));
    Some((line.core()[1], ghost))
}

/// The contact between a placed mover and a segment, with the normal pointing from the segment
/// toward the mover. `None` when they are apart; depth zero when they only touch.
///
/// A two-sided segment is a thin solid with round ends: near an endpoint the normal points from
/// that endpoint toward the mover's closest feature. A one-sided segment reports only while the
/// mover's core centre is strictly in front of its line, and follows the corner rule; where that
/// gives the face normal, the depth is measured along it.
pub fn segment_contact(mover: &Convex, segment: &Segment) -> Option<Contact> {
    let (moved, line) = relative(mover, segment, Vec2Fx::ZERO)?;
    let hit = contact(&moved, &line)?;
    let hit = Contact {
        point: hit.point.add(segment.a),
        ..hit
    };
    let Some((end, ghost)) = one_sided(segment, &line) else {
        return Some(hit);
    };
    let front = perp(wide(end));
    if dot(wide(moved.center()), front) <= 0 {
        return None;
    }
    let (feature, d) = classify(moved.core(), end);
    match verdict(feature, d.unwrap_or(wide(hit.normal)), end, ghost) {
        Verdict::Nothing => None,
        Verdict::Keep => Some(hit),
        Verdict::Face => {
            let length = i128::from(end.length_raw());
            let low = moved
                .core()
                .iter()
                .map(|&v| round_div(dot(wide(v), front), length).ok())
                .min()??;
            let depth = (i128::from(moved.radius().raw()) - low).max(0);
            Some(Contact {
                normal: front_normal(Vec2Fx::ZERO, end),
                depth: Fx(i32::try_from(depth).ok()?),
                ..hit
            })
        }
    }
}

/// The segments of a chain of `points` (an edge is a two-point chain), in order. A one-sided
/// segment's ghosts are its neighbors, wrapping when `closed`, else the chain's end `ghost`;
/// two-sided segments have none. Physics placement and the shape layer both build segments here,
/// so they cast against exactly the same segments.
pub fn chain_segments(
    points: &[Vec2Fx],
    closed: bool,
    ghost: [Option<Vec2Fx>; 2],
    sided: Sidedness,
) -> Vec<Segment> {
    let n = points.len();
    let count = if closed { n } else { n.saturating_sub(1) };
    let at = |i: usize| points[i % n];
    (0..count)
        .map(|i| {
            let before = (i > 0 || closed).then(|| at(i + n - 1));
            let after = (i + 2 < n || closed).then(|| at(i + 2));
            let ghost = match sided {
                Sidedness::One => [before.or(ghost[0]), after.or(ghost[1])],
                Sidedness::Two => [None, None],
            };
            Segment {
                a: at(i),
                b: at(i + 1),
                ghost,
                sided,
            }
        })
        .collect()
}

/// Casts a mover along `delta` against a segment, with the rules of [`cast`]: endpoint hits count,
/// a start that only touches counts when the motion goes into or along the segment, a start that
/// overlaps it reports time zero with no normal, and a zero displacement is an overlap test.
///
/// A one-sided segment is hit only when the mover's core centre starts strictly in front of its
/// line and the motion goes against the front normal; the normal at impact follows the corner
/// rule, and a hit the rule gives to the neighbor is a miss here.
pub fn segment_cast(mover: &Convex, segment: &Segment, delta: Vec2Fx) -> Option<CastHit> {
    let (moved, line) = relative(mover, segment, delta)?;
    let Some((end, ghost)) = one_sided(segment, &line) else {
        return cast(&moved, &line, delta).map(|hit| touch_normal(hit, &line, delta));
    };
    let front = perp(wide(end));
    if dot(wide(moved.center()), front) <= 0 || dot(wide(delta), front) >= 0 {
        return None;
    }
    let hit = touch_normal(cast(&moved, &line, delta)?, &line, delta);
    let Some(normal) = hit.normal else {
        return Some(hit);
    };
    let pose = moved.translate(delta.scale(hit.toi));
    let (feature, d) = classify(pose.core(), end);
    match verdict(feature, d.unwrap_or(wide(normal)), end, ghost) {
        Verdict::Nothing => None,
        Verdict::Keep => Some(hit),
        Verdict::Face => Some(CastHit {
            normal: Some(front_normal(Vec2Fx::ZERO, end)),
            ..hit
        }),
    }
}

/// A zero-radius mover touching a zero-radius segment has no round normal there, so the face that
/// meets the motion stands in, or the reverse of the motion when it runs along the line.
fn touch_normal(hit: CastHit, line: &Convex, delta: Vec2Fx) -> CastHit {
    if hit.normal != Some(Vec2Fx::ZERO) {
        return hit;
    }
    let back = Vec2Fx::new(delta.x.neg(), delta.y.neg()).normalize_or_zero();
    let normal = match line.core() {
        &[_, end] => {
            let face = front_normal(Vec2Fx::ZERO, end);
            match dot(wide(face), wide(delta)).signum() {
                1 => Vec2Fx::new(face.x.neg(), face.y.neg()),
                -1 => face,
                _ => back,
            }
        }
        _ => back,
    };
    CastHit {
        normal: Some(normal),
        ..hit
    }
}
