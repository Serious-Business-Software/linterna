//! Fixed-point convex geometry: shape placement, closest features, and contacts.
//!
//! Every shape is a convex core polygon inflated by a radius, so circles, boxes, polygons and
//! capsules share one representation. All arithmetic widens to `i64` or `i128` before dividing or
//! multiplying, so coordinates anywhere in the configured scene never wrap.

use crate::math::{rotate, sin_cos};
use crate::*;

/// A contact between two placed convex shapes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Contact {
    /// Midpoint of the two deepest supporting points; it lies in the overlap region.
    pub point: Vec2Fx,
    /// Unit normal pointing from `second` toward `first`.
    pub normal: Vec2Fx,
    /// Penetration along the normal. Zero when the shapes only touch.
    pub depth: Fx,
}

/// A convex shape placed in the world's origin-relative frame.
///
/// The core is a convex polygon with at least one vertex, inflated by `radius`: one vertex for a
/// circle's centre, two for a capsule's segment, and the outline for a box or polygon.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Convex {
    core: Vec<Vec2Fx>,
    radius: Fx,
}

impl Convex {
    fn new(core: Vec<Vec2Fx>, radius: Fx) -> Self {
        Self { core, radius }
    }

    /// The core polygon, in counterclockwise order.
    pub fn core(&self) -> &[Vec2Fx] {
        &self.core
    }

    /// The inflation radius around the core.
    pub fn radius(&self) -> Fx {
        self.radius
    }

    /// Average of the core vertices, which always lies inside the core.
    pub fn center(&self) -> Vec2Fx {
        let count = self.core.len() as i128;
        let sum = self.core.iter().fold((0i128, 0i128), |sum, v| {
            (sum.0 + i128::from(v.x.0), sum.1 + i128::from(v.y.0))
        });
        Vec2Fx::new(Fx((sum.0 / count) as i32), Fx((sum.1 / count) as i32))
    }

    /// The same shape moved by `delta`.
    pub fn translate(&self, delta: Vec2Fx) -> Self {
        Self {
            core: self.core.iter().map(|&v| v.add(delta)).collect(),
            radius: self.radius,
        }
    }
}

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
        ConvexShape::Circle { radius } => Convex::new(vec![center], *radius),
        ConvexShape::Aabb { half_extents } => Convex::new(
            rectangle(body.add(local.offset), *half_extents, Fx::ZERO, Fx::ONE),
            Fx::ZERO,
        ),
        ConvexShape::Box { half_extents } => Convex::new(
            rectangle(center, *half_extents, sin_local, cos_local),
            Fx::ZERO,
        ),
        ConvexShape::Polygon { vertices } => Convex::new(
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
            Convex::new(vec![center.sub(axis), center.add(axis)], *radius)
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
