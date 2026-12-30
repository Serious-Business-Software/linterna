//! What an edit would change, as a surface to show before it is made.

use crate::chunk::{Chunk, FAR, SAMPLES, Slot};
use crate::def::FieldError3;
use crate::edit::FieldEdit3;
use crate::field::{Base, Field3};
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::sync::Arc;
use alloc::vec::Vec;
use fixed::{StateHash, Vec3Fx};

/// The outside of what a [`FieldEdit3`] would change: of the ground that would go, that would come, or that would be
/// painted. It lies exactly on the ground where the change ends there. See [`Field3::preview`].
///
/// It is for drawing. Keep it out of the state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FieldPreview3 {
    /// In metres from the zero point of the world.
    pub points: Vec<Vec3Fx>,
    /// One for each point, one long, pointing out of the change.
    pub normals: Vec<Vec3Fx>,
    /// Places in `points`, counterclockwise seen from outside.
    pub triangles: Vec<[u32; 3]>,
}

impl Field3 {
    /// What `edit` would change, without making it. Nothing to change gives an empty preview.
    ///
    /// The errors are those of [`Field3::edit`], but for [`FieldError3::Full`]: a clone of the field, which is cheap,
    /// tells that when the edit is made on it.
    pub fn preview(&self, edit: &FieldEdit3) -> Result<FieldPreview3, FieldError3> {
        let reached = self.checked(edit)?;
        // The change is a solid of its own, in a field where there is nothing else.
        let mut change = Field3 {
            base: Arc::new(Base {
                def: self.base.def.clone(),
                corner: self.base.corner,
                slots: alloc::vec![Slot::Air; self.base.slots.len()],
                hash: StateHash { a: 0, b: 0 },
            }),
            edits: BTreeMap::new(),
            sum: StateHash { a: 0, b: 0 },
        };
        let mut blocks = BTreeSet::new();
        // Every chunk near the shape is written, changed or not: where a surface ends at the side of one, its place depends on
        // the samples across.
        for chunk in reached {
            let mut distance = [FAR; SAMPLES];
            self.each_sample(edit, chunk, |i, _, samples| {
                distance[i] = edit.difference(samples);
            });
            let slot = Slot::of(Chunk::new(distance, [0; SAMPLES]));
            if slot == Slot::Air {
                continue;
            }
            change.edits.insert(self.place_of(chunk), slot);
            // The surface between two chunks belongs to the block of the lower one.
            blocks.extend((0..8).filter_map(|i| {
                let low = |k: usize| chunk[k].checked_sub(i >> k & 1);
                Some([low(2)?, low(1)?, low(0)?])
            }));
        }
        let mut out = FieldPreview3::default();
        for [z, y, x] in blocks {
            let block = [x, y, z].map(|b| b as u32);
            let (corner, surface) = (change.block_corner(block), change.surface(block));
            // One point stands for a whole cell. In the cells along the rim it would lie between the ground and the walls
            // of the hole, under the ground, so there it is lifted onto it.
            let shift = self.base.def.cell.shift();
            let cell = |p: &Vec3Fx| [p.x, p.y, p.z].map(|c| c.0 >> shift);
            let ground = self.surface(block);
            let ways = ground.points.iter().map(cell).zip(ground.normals);
            let ways: BTreeMap<_, _> = ways.collect();
            // A block has points of its neighbours too. Only those in use are kept.
            let mut places = alloc::vec![u32::MAX; surface.points.len()];
            for triangle in surface.triangles {
                out.triangles.push(triangle.map(|p| {
                    let p = p as usize;
                    if places[p] == u32::MAX {
                        places[p] = out.points.len() as u32;
                        let mut at = corner.add_sat(surface.points[p]);
                        if let Some(up) = ways.get(&cell(&surface.points[p])) {
                            at = at.sub_sat(up.scale_sat(self.distance(at)));
                        }
                        out.points.push(at);
                        out.normals.push(surface.normals[p]);
                    }
                    places[p]
                }));
            }
        }
        Ok(out)
    }
}
