//! Digging, filling and painting.

use crate::chunk::{Chunk, FAR, SIDE, Slot};
use crate::def::FieldError3;
use crate::field::{Field3, REACH, cube_clear, cubes, middle, place, stored};
use crate::join::{How, Join};
use crate::raw;
use crate::shape::Shape3;
use alloc::vec::Vec;
use fixed::{Aabb3, Fx, Vec3Fx};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Action {
    Carve,
    Fill,
    Paint,
}

/// One change to a [`Field3`]. The same edit made twice in a row changes nothing the second time, unless it blends.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FieldEdit3 {
    action: Action,
    shape: Shape3,
    #[serde(with = "raw::blend", default)]
    blend: Fx,
}

impl FieldEdit3 {
    pub const MOST_NODES: usize = 16;
    pub const MOST_CHUNKS: usize = 64;

    fn new(action: Action, shape: Shape3) -> FieldEdit3 {
        let blend = Fx::ZERO;
        FieldEdit3 {
            action,
            shape,
            blend,
        }
    }

    /// Takes the shape out of the ground.
    pub fn carve(shape: Shape3) -> FieldEdit3 {
        FieldEdit3::new(Action::Carve, shape)
    }

    /// Adds the shape to the ground, of what the shape is made of.
    pub fn fill(shape: Shape3) -> FieldEdit3 {
        FieldEdit3::new(Action::Fill, shape)
    }

    /// Makes the ground inside the shape of what the shape is made of. The surface stays.
    pub fn paint(shape: Shape3) -> FieldEdit3 {
        FieldEdit3::new(Action::Paint, shape)
    }

    /// Rounds the rim of a hole, or melts an addition into the ground, within `blend` metres of the seam and at most
    /// one and a half cells. It eats or adds a little more each time the same edit is made, so keep it for single
    /// edits such as an explosion, not for a drill that works every tick.
    pub fn blended(mut self, blend: Fx) -> FieldEdit3 {
        self.blend = blend.max(Fx::ZERO);
        self
    }

    /// How far a sample is from the solid that the edit takes away, adds or paints: from what it is, what the shape is
    /// there, and what it would become.
    pub(crate) fn difference(&self, [was, new, now]: [(i8, u8); 3]) -> i8 {
        match self.action {
            Action::Carve => was.0.max(now.0.saturating_neg()),
            Action::Fill => now.0.max(was.0.saturating_neg()),
            // Ground that is made of the paint already is not painted.
            Action::Paint if was.1 == now.1 => was.0.max(new.0).saturating_abs(),
            Action::Paint => was.0.max(new.0),
        }
    }

    /// How far from the shape a stored distance can still change: two cells, the blend, and what rounding can add.
    fn margin(&self, cell_shift: u32) -> i64 {
        (2 << cell_shift) + i64::from(self.blend.0) + 4 + self.shape.node_count() as i64
    }
}

/// What an edit did. Volumes are counted in whole cells.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edited3 {
    /// How many chunks changed.
    pub chunks: u32,
    /// The box that holds every change of the surface or the material, `None` if nothing changed.
    pub bounds: Option<Aabb3>,
    cell_shift: u32,
    /// Material, cells taken, cells added.
    cells: Vec<(u8, u32, u32)>,
}

impl Edited3 {
    fn volume(&self, material: u8, count: impl Fn(&(u8, u32, u32)) -> u32) -> Fx {
        let cells = self.cells.iter().find(|c| c.0 == material).map_or(0, count);
        let raw = u64::from(cells) << (3 * self.cell_shift - 32);
        Fx(raw.min(i32::MAX as u64) as i32)
    }

    /// Cubic metres of `material` that are gone, dug out or painted over.
    pub fn taken(&self, material: u8) -> Fx {
        self.volume(material, |c| c.1)
    }

    /// Cubic metres of `material` that are new, filled in or painted on.
    pub fn added(&self, material: u8) -> Fx {
        self.volume(material, |c| c.2)
    }
}

/// The samples that changed, as a box, and how many cells of each material came and went.
struct Tally {
    low: [usize; 3],
    high: [usize; 3],
    cells: Vec<(u32, u32)>,
}

impl Field3 {
    /// The chunks that `edit` may change, by their place on each axis.
    fn reached(&self, edit: &FieldEdit3) -> Vec<[usize; 3]> {
        let (def, corner) = (&self.base.def, self.base.corner);
        let shift = def.cell.shift();
        let margin = edit.margin(shift);
        let last = def.samples.map(|n| i64::from(n) / SIDE as i64 - 1);
        let corner_raw = [corner.x, corner.y, corner.z].map(|c| i64::from(c.0));
        let (mut low, mut high) = ([0; 3], last);
        if let Some(bounds) = edit.shape.raw_bounds() {
            let chunk = |i: usize, raw: i64| (raw - corner_raw[i]) >> (shift + 4);
            low = [0, 1, 2].map(|i| chunk(i, bounds[0][i] - margin).max(0));
            high = [0, 1, 2].map(|i| chunk(i, bounds[1][i] + margin).min(last[i]));
        }
        let mut found = Vec::new();
        for z in low[2]..=high[2] {
            for y in low[1]..=high[1] {
                for x in low[0]..=high[0] {
                    let chunk = [x, y, z].map(|c| c as usize);
                    let d = edit.shape.distance(place(def, corner, middle(chunk)));
                    let idle = match self.slot(self.place_of(chunk)) {
                        Slot::Air => edit.action != Action::Fill,
                        Slot::Solid(_) => edit.action == Action::Fill,
                        Slot::Stored(_) => false,
                    };
                    if !idle && i64::from(d.0) <= (REACH << (shift - 5)) + margin {
                        found.push(chunk);
                    }
                }
            }
        }
        found
    }

    pub(crate) fn place_of(&self, [x, y, z]: [usize; 3]) -> u32 {
        let [nx, ny, _] = self.base.def.samples.map(|n| n as usize / SIDE);
        (x + nx * (y + ny * z)) as u32
    }

    /// Calls `see` for each sample of a chunk that `edit` may change: its place in the chunk, what it is, what the shape
    /// is there, and what the edit would make of it.
    pub(crate) fn each_sample(
        &self,
        edit: &FieldEdit3,
        chunk: [usize; 3],
        mut see: impl FnMut(usize, [usize; 3], [(i8, u8); 3]),
    ) {
        let (def, corner) = (&self.base.def, self.base.corner);
        let shift = def.cell.shift();
        let how = if edit.action == Action::Fill {
            How::Union
        } else {
            How::Subtract
        };
        let join = Join {
            how,
            blend: edit.blend,
        };
        let ground = |(d, material): (i8, u8)| (Fx(i32::from(d) << (shift - 6)), material);
        let (deepest, _) = ground((-FAR, 0));
        let (distance, material) = self.slot(self.place_of(chunk)).samples();
        let mut room = Vec::new();
        let clear = cube_clear(shift, edit.margin(shift));
        let near = cubes(def, corner, chunk)
            .filter(|(middle, _)| i64::from(edit.shape.distance(*middle).0) <= clear);
        for (i, at) in near.flat_map(|(_, samples)| samples) {
            let was = (distance[i], material[i]);
            // The outermost samples stay, so that no tunnel opens into nothing.
            if (0..3).any(|i| at[i] == 0 || at[i] + 1 == def.samples[i] as usize) {
                continue;
            }
            let new = edit
                .shape
                .sample(place(def, corner, at.map(|v| 2 * v)), &mut room);
            let now = match edit.action {
                Action::Paint if was.0 < 0 && new.0.0 < 0 => (was.0, new.1),
                Action::Paint => was,
                Action::Carve => stored(join.apply(ground(was), new), shift),
                // A field does not know how deep its own ground is. An addition must not claim to be deeper,
                // or it would change what deep ground is made of.
                Action::Fill => stored(join.apply(ground(was), (new.0.max(deepest), new.1)), shift),
            };
            see(i, at, [was, stored(new, shift), now]);
        }
    }

    /// The chunk after the edit, `None` if it stays as it is.
    fn changed(&self, edit: &FieldEdit3, chunk: [usize; 3], tally: &mut Tally) -> Option<Slot> {
        let (mut distance, mut material) = self.slot(self.place_of(chunk)).samples();
        let mut changed = false;
        self.each_sample(edit, chunk, |i, at, [was, _, now]| {
            if now == was {
                return;
            }
            (distance[i], material[i], changed) = (now.0, now.1, true);
            tally.low = [0, 1, 2].map(|i| tally.low[i].min(at[i]));
            tally.high = [0, 1, 2].map(|i| tally.high[i].max(at[i]));
            if (was.0 < 0) != (now.0 < 0) || was.1 != now.1 {
                tally.cells[usize::from(was.1)].0 += u32::from(was.0 < 0);
                tally.cells[usize::from(now.1)].1 += u32::from(now.0 < 0);
            }
        });
        changed.then(|| Slot::of(Chunk::new(distance, material)))
    }

    /// The chunks that `edit` may change, or what is wrong with it.
    pub(crate) fn checked(&self, edit: &FieldEdit3) -> Result<Vec<[usize; 3]>, FieldError3> {
        if edit.shape.node_count() > FieldEdit3::MOST_NODES {
            return Err(FieldError3::EditNodes(edit.shape.node_count()));
        }
        if edit.blend.0 > 3 << (self.base.def.cell.shift() - 1) {
            return Err(FieldError3::Blend);
        }
        let reached = self.reached(edit);
        if reached.len() > FieldEdit3::MOST_CHUNKS {
            return Err(FieldError3::TooLarge(reached.len()));
        }
        Ok(reached)
    }

    /// Digs, fills or paints. On an error the field is as it was.
    pub fn edit(&mut self, edit: &FieldEdit3) -> Result<Edited3, FieldError3> {
        let cell_shift = self.base.def.cell.shift();
        let reached = self.checked(edit)?;
        let mut tally = Tally {
            low: [usize::MAX; 3],
            high: [0; 3],
            cells: alloc::vec![(0, 0); 256],
        };
        let mut changed = Vec::new();
        for chunk in reached {
            if let Some(slot) = self.changed(edit, chunk, &mut tally) {
                changed.push((self.place_of(chunk), slot));
            }
        }
        let more = |(chunk, slot): &(u32, Slot)| {
            let (was, is) = (
                self.edits.contains_key(chunk),
                *slot != self.base.slots[*chunk as usize],
            );
            i64::from(is) - i64::from(was)
        };
        let count = self.edits.len() as i64 + changed.iter().map(more).sum::<i64>();
        if count > i64::from(self.base.def.edited_chunks) {
            return Err(FieldError3::Full);
        }
        let chunks = changed.len() as u32;
        for (chunk, slot) in changed {
            self.put(chunk, slot);
        }
        let bounds = (chunks > 0).then(|| {
            // A sample moves the surface in the cells around it.
            let at = |v: [usize; 3]| place(&self.base.def, self.base.corner, v.map(|v| 2 * v));
            let cell = Vec3Fx::splat(self.base.def.cell.size());
            Aabb3 {
                min: at(tally.low).sub(cell),
                max: at(tally.high).add(cell),
            }
        });
        let cells = (0..=255u8).zip(tally.cells).filter(|(_, c)| *c != (0, 0));
        let cells = cells
            .map(|(material, (taken, added))| (material, taken, added))
            .collect();
        Ok(Edited3 {
            chunks,
            bounds,
            cell_shift,
            cells,
        })
    }
}
