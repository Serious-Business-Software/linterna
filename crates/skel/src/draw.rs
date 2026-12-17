//! Drawing a pose (rules 18 and 21): one `DrawItem::Mesh` per visible slot, in draw order, with a slot's id fixed
//! across ticks; and a debug view of bones and bounding boxes.

use crate::geometry::tint;
use crate::pose::Pose;
use crate::skeleton::Skeleton;
use fixed::{Fx, Vec2Fx, WorldPos};
use game::{DrawIds, DrawItem, DrawList, Rgba, Space, StrokeRing};

/// The bone and box lines of `draw_bones`: a sixteenth of a unit wide.
const LINE_WIDTH: Fx = Fx(4096);
const BONE_COLOR: Rgba = Rgba::new(255, 196, 64, 255);
const BOX_COLOR: Rgba = Rgba::new(64, 220, 255, 255);

impl Skeleton {
    /// Draws `pose`'s geometry at `at` (skeleton space to world: translate only; turn or scale by setting the root
    /// bone), one `DrawItem::Mesh` per visible slot in draw order, in `space`, with `snap` passed to every item.
    /// Ids are `ids.take(slot count)`, slot `i` at `base + i`, so a slot keeps its id across ticks (rule 21).
    /// Each item's tint is the slot's colour times `tint`. Attachments whose sprite is unbound draw nothing.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        pose: &Pose,
        at: WorldPos,
        space: Space,
        snap: bool,
        layer: i8,
        tint_by: Rgba,
        ids: &mut DrawIds,
        out: &mut DrawList,
    ) {
        let slots = self.data().data().slots.len() as u32;
        let base = ids.take(slots);
        for item in pose.geometry(self).items {
            let Some(sprite) = item.sprite else {
                continue;
            };
            let indices = item.triangles.iter().flatten().copied().collect();
            let mesh = DrawItem::Mesh {
                origin: at,
                sprite,
                frame: item.frame,
                points: item.points,
                uvs: item.uvs,
                indices,
                tint: tint(item.color, tint_by),
                layer,
            };
            out.push_in(space, base.saturating_add(u32::from(item.slot)), snap, mesh);
        }
    }

    /// Bones as lines from their origin to the point at their length (a bone of length 0 as a short tick along its
    /// x axis), and bounding boxes as closed outlines, as two world-space `Polyline` items with ids `id` and
    /// `id + 1`, drawn above layer 0 items on layer 100.
    pub fn draw_bones(&self, pose: &Pose, at: WorldPos, id: u32, out: &mut DrawList) {
        let data = self.data().data();
        let tick = Vec2Fx::new(Fx(16384), Fx::ZERO);
        let bones = data.bones.iter().zip(&pose.bones).map(|(bone, world)| {
            let end = if bone.length == Fx::ZERO {
                tick
            } else {
                Vec2Fx::new(bone.length, Fx::ZERO)
            };
            StrokeRing {
                points: vec![world.apply(Vec2Fx::ZERO), world.apply(end)],
                closed: false,
            }
        });
        let boxes = (0..data.slots.len()).filter_map(|s| {
            let slot = crate::ids::SlotId::new(s, data);
            let points = pose.bounds(self, slot)?;
            Some(StrokeRing {
                points,
                closed: true,
            })
        });
        let rings = [
            (bones.collect::<Vec<_>>(), BONE_COLOR),
            (boxes.collect(), BOX_COLOR),
        ];
        for (k, (rings, color)) in rings.into_iter().enumerate() {
            let item = DrawItem::Polyline {
                origin: at,
                rings,
                width: LINE_WIDTH,
                color,
                layer: 100,
            };
            out.push_in(Space::World, id.saturating_add(k as u32), false, item);
        }
    }
}
