//! Placement of collider shapes into the origin-relative frame of the convex kernels.

use crate::math::{rotate, sin_cos};
use crate::*;

/// Places a collider shape in the origin-relative frame.
///
/// `body` and `rotation` are the owner's pose and `local` the collider's offset and angle. A box,
/// polygon, capsule or circle rotates its offset and its axes with the owner; an axis-aligned box
/// keeps world axes and an unrotated offset, as the contract requires.
pub fn place_shape(shape: &ConvexShape, body: Vec2Fx, rotation: Angle, local: LocalPose) -> Convex {
    let (sin, cos) = sin_cos(rotation);
    let (sin_local, cos_local) = sin_cos(rotation.wrapping_add(local.rotation));
    let center = body.add(rotate(local.offset, sin, cos));
    match shape {
        ConvexShape::Circle { radius } => Convex::from_parts_unchecked(vec![center], *radius),
        ConvexShape::Aabb { half_extents } => Convex::from_parts_unchecked(
            rectangle(body.add(local.offset), *half_extents, Fx::ZERO, Fx::ONE),
            Fx::ZERO,
        ),
        ConvexShape::Box { half_extents } => Convex::from_parts_unchecked(
            rectangle(center, *half_extents, sin_local, cos_local),
            Fx::ZERO,
        ),
        ConvexShape::Polygon { vertices } => Convex::from_parts_unchecked(
            vertices
                .iter()
                .map(|&vertex| center.add(rotate(vertex, sin_local, cos_local)))
                .collect(),
            Fx::ZERO,
        ),
        ConvexShape::Capsule {
            half_segment,
            radius,
        } => {
            let axis = rotate(Vec2Fx::new(Fx::ZERO, *half_segment), sin_local, cos_local);
            Convex::from_parts_unchecked(vec![center.sub(axis), center.add(axis)], *radius)
        }
    }
}

fn rectangle(center: Vec2Fx, half: Vec2Fx, sin: Fx, cos: Fx) -> Vec<Vec2Fx> {
    [
        Vec2Fx::new(half.x.neg(), half.y.neg()),
        Vec2Fx::new(half.x, half.y.neg()),
        Vec2Fx::new(half.x, half.y),
        Vec2Fx::new(half.x.neg(), half.y),
    ]
    .iter()
    .map(|&corner| center.add(rotate(corner, sin, cos)))
    .collect()
}

/// Places an edge's or chain's segments in the origin-relative frame, as `(segment index, segment)`
/// in ascending index, with each interior segment's neighbors (or a closed chain's wrap, or the
/// shape's end ghosts) as ghosts on one-sided segments. Other shapes give nothing.
pub(crate) fn place_segments(
    shape: &ColliderShape,
    body: Vec2Fx,
    rotation: Angle,
    local: LocalPose,
) -> Vec<(u32, geom::Segment)> {
    let Some((points, closed, ghost, sided, first)) = shape.segment_parts() else {
        return Vec::new();
    };
    let (sin, cos) = sin_cos(rotation);
    let (sin_local, cos_local) = sin_cos(rotation.wrapping_add(local.rotation));
    let center = body.add(rotate(local.offset, sin, cos));
    let place = |p: Vec2Fx| center.add(rotate(p, sin_local, cos_local));
    let placed: Vec<Vec2Fx> = points.iter().map(|&p| place(p)).collect();
    let n = placed.len();
    let count = if closed { n } else { n - 1 };
    let at = |i: usize| placed[i % n];
    (0..count)
        .map(|i| {
            let before = (i > 0 || closed).then(|| at(i + n - 1));
            let after = (i + 2 < n || closed).then(|| at(i + 2));
            let ghost = match sided {
                Sidedness::One => [
                    before.or(ghost[0].map(place)),
                    after.or(ghost[1].map(place)),
                ],
                Sidedness::Two => [None, None],
            };
            let (a, b) = (at(i), at(i + 1));
            (first + i as u32, geom::Segment { a, b, ghost, sided })
        })
        .collect()
}
