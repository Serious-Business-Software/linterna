//! [`Shape3`]: a shape as a value.

use crate::raw;
use crate::solid::Solid;
use fixed::{Fx, Vec3Fx};
use serde::{Deserialize, Serialize};

/// A smooth 3D shape made from formulas, in metres. It is a value: clone it, keep it in a state, save it, or write it
/// in a level file, where every number is its raw Q16.16 integer (`65536` is one).
///
/// Sizes below zero count as zero, which leaves nothing solid.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shape3 {
    #[serde(with = "raw::vec3")]
    at: Vec3Fx,
    solid: Solid,
}

fn size(v: Fx) -> Fx {
    v.max(Fx::ZERO)
}

impl Shape3 {
    fn of(at: Vec3Fx, solid: Solid) -> Shape3 {
        Shape3 { at, solid }
    }

    /// A ball around the zero point.
    pub fn ball(radius: Fx) -> Shape3 {
        let radius = size(radius);
        Shape3::of(Vec3Fx::ZERO, Solid::Ball { radius })
    }

    /// A block around the zero point, `half` of its size to each side. `round` is the radius of its edges and corners,
    /// at most the smallest half; the block keeps its size.
    pub fn block(half: Vec3Fx, round: Fx) -> Shape3 {
        let half = Vec3Fx::new(size(half.x), size(half.y), size(half.z));
        let round = size(round).min(half.x).min(half.y).min(half.z);
        Shape3::of(Vec3Fx::ZERO, Solid::Block { half, round })
    }

    /// Every point within `radius` of the line from `a` to `b`: a tunnel, or the way a drill went.
    pub fn capsule(a: Vec3Fx, b: Vec3Fx, radius: Fx) -> Shape3 {
        let (along, radius) = (b.sub_sat(a), size(radius));
        Shape3::of(a, Solid::Capsule { along, radius })
    }

    /// Everything below `height`.
    pub fn ground(height: Fx) -> Shape3 {
        Shape3::of(Vec3Fx::new(Fx::ZERO, height, Fx::ZERO), Solid::Ground)
    }

    /// The shape moved by `by`.
    pub fn at(mut self, by: Vec3Fx) -> Shape3 {
        self.at = self.at.add_sat(by);
        self
    }

    /// How far `p` is from the surface: below zero inside, zero on it. It is never more than the true distance, so a
    /// ball of this radius around `p` holds no surface.
    pub fn distance(&self, p: Vec3Fx) -> Fx {
        self.solid.distance(p.sub_sat(self.at))
    }
}
