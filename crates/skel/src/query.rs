//! Queries for play (rule 19): bones, bounding boxes, hit tests and points, from the same skinned positions as
//! `geometry`, so a hit box is exactly where it is drawn at that tick.

use crate::data::Attachment;
use crate::geometry::skin_points;
use crate::ids::{BoneId, SlotId};
use crate::pose::Pose;
use crate::skeleton::Skeleton;
use fixed::{Affine, Angle, Sat, Vec2Fx};

/// Whether `p` lies on the segment from `a` to `b`.
fn on_segment(p: (i128, i128), a: (i128, i128), b: (i128, i128)) -> bool {
    let cross = (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0);
    let within = |v: i128, s: i128, e: i128| s.min(e) <= v && v <= s.max(e);
    cross == 0 && within(p.0, a.0, b.0) && within(p.1, a.1, b.1)
}

/// The even-odd rule with integer cross products; a point on an edge is inside.
pub fn polygon_contains(polygon: &[Vec2Fx], p: Vec2Fx) -> bool {
    let raw = |v: Vec2Fx| (i128::from(v.x.raw()), i128::from(v.y.raw()));
    let p = raw(p);
    let mut inside = false;
    for (i, a) in polygon.iter().enumerate() {
        let (a, b) = (raw(*a), raw(polygon[(i + 1) % polygon.len()]));
        if on_segment(p, a, b) {
            return true;
        }
        if (a.1 > p.1) != (b.1 > p.1) {
            // p is left of the crossing point of the edge with the horizontal line through p.
            let lhs = (p.0 - a.0) * (b.1 - a.1);
            let rhs = (p.1 - a.1) * (b.0 - a.0);
            if (b.1 > a.1 && lhs < rhs) || (b.1 < a.1 && lhs > rhs) {
                inside = !inside;
            }
        }
    }
    inside
}

impl Pose {
    /// A bone's world transform in (flipped) skeleton space.
    pub fn bone(&self, bone: BoneId) -> Affine {
        self.bones
            .get(bone.index())
            .copied()
            .unwrap_or(Affine::IDENTITY)
    }

    /// The attachment `slot` shows, through the skin set, with its slot bone's transform.
    fn showing<'a>(&self, skeleton: &'a Skeleton, slot: usize) -> Option<(&'a Attachment, Affine)> {
        let data = skeleton.data().data();
        let name = self.slots.get(slot)?.attachment.as_deref()?;
        let (_, attachment) = data.resolve(&skeleton.skin_indices(), slot as u16, name)?;
        let bone = self
            .bones
            .get(usize::from(data.slots.get(slot)?.bone))
            .copied()?;
        Some((attachment, bone))
    }

    /// The polygon of the bounding box `slot` shows, in skeleton space.
    pub fn bounds(&self, skeleton: &Skeleton, slot: SlotId) -> Option<Vec<Vec2Fx>> {
        match self.showing(skeleton, slot.index())? {
            (Attachment::BoundingBox { vertices }, bone) => {
                let mut sat = Sat::default();
                let flip = skeleton.flip();
                Some(skin_points(
                    vertices,
                    bone,
                    &self.bones,
                    None,
                    flip,
                    &mut sat,
                ))
            }
            _ => None,
        }
    }

    /// The topmost slot in draw order whose bounding box contains `p`.
    pub fn contains(&self, skeleton: &Skeleton, p: Vec2Fx) -> Option<SlotId> {
        let data = skeleton.data().data();
        self.draw_order.iter().rev().find_map(|&slot| {
            let id = SlotId::new(usize::from(slot), data);
            polygon_contains(&self.bounds(skeleton, id)?, p).then_some(id)
        })
    }

    /// The position and angle of the point attachment `slot` shows, in skeleton space.
    pub fn point(&self, skeleton: &Skeleton, slot: SlotId) -> Option<(Vec2Fx, Angle)> {
        match self.showing(skeleton, slot.index())? {
            (Attachment::Point { x, y, rotation }, bone) => {
                let (sin, cos) = Angle::from_degrees_fx(*rotation).sin_cos();
                let dir = bone.apply_vector(Vec2Fx::new(cos, sin));
                Some((bone.apply(Vec2Fx::new(*x, *y)), Angle::atan2(dir.y, dir.x)))
            }
            _ => None,
        }
    }
}
