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
