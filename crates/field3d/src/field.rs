//! [`Field3`]: ground as distances near its surface.

use crate::chunk::{Chunk, FAR, SAMPLES, SIDE, Slot, index};
use crate::def::{FieldDef3, FieldError3};
use crate::join::Sample;
use crate::shape::Shape3;
use alloc::collections::BTreeMap;
use alloc::sync::Arc;
use alloc::vec::Vec;
use fixed::{Aabb3, Fx, StateHash, Vec3Fx};

/// Ground made from a formula, kept as a distance and a material at each point of a grid. Cloning one is cheap: the
/// clones share what neither has changed.
///
/// All positions are metres from the zero point of the world. Outside the box of its samples a field is empty.
#[derive(Clone, PartialEq, Eq)]
pub struct Field3 {
    pub(crate) base: Arc<Base>,
    /// The chunks that differ from the base, by their place in its list.
    pub(crate) edits: BTreeMap<u32, Slot>,
    /// The hashes of all edits added up, kept current by each edit.
    pub(crate) sum: StateHash,
}

/// What the formula made. It never changes.
#[derive(PartialEq, Eq)]
pub(crate) struct Base {
    pub def: FieldDef3,
    pub corner: Vec3Fx,
    pub slots: Vec<Slot>,
    /// Of the shape of the grid and of every chunk.
    pub hash: StateHash,
}

impl core::fmt::Debug for Field3 {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let def = &self.base.def;
        write!(f, "Field3({:?} samples, {:?} cells)", def.samples, def.cell)
    }
}

/// A sample as it is kept: 64ths of a cell, and no material far out in the air, where none can matter.
pub(crate) fn stored((d, material): Sample, cell_shift: u32) -> (i8, u8) {
    let step = cell_shift - 6;
    let rounded = (i64::from(d.0) + (1 << (step - 1))) >> step;
    let d = rounded.clamp(-i64::from(FAR), i64::from(FAR)) as i8;
    (d, if d == FAR { 0 } else { material })
}

/// How far the samples of a chunk are from its middle, in 32nds of a cell: 7.5 cells each way is under 13.
pub(crate) const REACH: i64 = 13 * 32;

/// The place of a sample, counted in half cells so that the middle of a chunk has one too.
pub(crate) fn place(def: &FieldDef3, corner: Vec3Fx, half_cells: [usize; 3]) -> Vec3Fx {
    let at = |i: usize, c: Fx| Fx(c.0 + ((half_cells[i] as i32) << (def.cell.shift() - 1)));
    Vec3Fx::new(at(0, corner.x), at(1, corner.y), at(2, corner.z))
}

pub(crate) fn middle(chunk: [usize; 3]) -> [usize; 3] {
    chunk.map(|c| 2 * SIDE * c + SIDE - 1)
}

/// The same for a cube of 4 by 4 by 4 samples: 1.5 cells each way is under 2.625.
const CUBE_REACH: i64 = 84;

/// How far a surface can be from the middle of a cube and still matter to a sample in it, when nothing past `margin`
/// from a sample does.
pub(crate) fn cube_clear(cell_shift: u32, margin: i64) -> i64 {
    (CUBE_REACH << (cell_shift - 5)) + margin
}

/// The 64 cubes of a chunk: the middle of each, and its samples with their places in the chunk.
pub(crate) fn cubes(
    def: &FieldDef3,
    corner: Vec3Fx,
    chunk: [usize; 3],
) -> impl Iterator<Item = (Vec3Fx, impl Iterator<Item = (usize, [usize; 3])>)> {
    let four = |i: usize| [i % 4, i / 4 % 4, i / 16];
    (0..64).map(move |cube| {
        let low = [0, 1, 2].map(|k| SIDE * chunk[k] + 4 * four(cube)[k]);
        let samples = (0..64).map(move |i| {
            let at = [0, 1, 2].map(|k| low[k] + four(i)[k]);
            (index(at[0], at[1], at[2]), at)
        });
        (place(def, corner, low.map(|v| 2 * v + 3)), samples)
    })
}

fn bake(def: &FieldDef3, corner: Vec3Fx, chunk: [usize; 3], room: &mut Vec<Sample>) -> Slot {
    let shift = def.cell.shift();
    // Two cells, past which every distance is stored the same, and what rounding can add.
    let margin = (2 << shift) + 4 + def.base.node_count() as i64;
    // What a whole region is, if it is all the same.
    let uniform = |near: &Shape3, d: Fx, clear: i64| match i64::from(d.0) {
        d if d > clear => Some((FAR, 0)),
        d if d < -clear => near.one_material().map(|m| (-FAR, m)),
        _ => None,
    };
    let reach = REACH << (shift - 5);
    let (near, d) = def.base.near(place(def, corner, middle(chunk)), reach);
    match uniform(&near, d, reach + margin) {
        Some((FAR, _)) => return Slot::Air,
        Some((_, material)) => return Slot::Solid(material),
        None => {}
    }
    let (mut distance, mut material) = ([0i8; SAMPLES], [0u8; SAMPLES]);
    for (middle, samples) in cubes(def, corner, chunk) {
        let (nearer, d) = near.near(middle, cube_clear(shift, 0));
        let all = uniform(&nearer, d, cube_clear(shift, margin));
        for (i, at) in samples {
            let one = || {
                stored(
                    nearer.sample(place(def, corner, at.map(|v| 2 * v)), room),
                    shift,
                )
            };
            (distance[i], material[i]) = all.unwrap_or_else(one);
        }
    }
    Slot::of(Chunk::new(distance, material))
}

fn base_hash(def: &FieldDef3, corner: Vec3Fx, slots: &[Slot]) -> StateHash {
    let ([x, y, z], corner) = (
        def.samples,
        [corner.x, corner.y, corner.z].map(|c| c.0.cast_unsigned()),
    );
    let grid = [
        def.cell.shift(),
        x,
        y,
        z,
        corner[0],
        corner[1],
        corner[2],
        def.edited_chunks,
    ];
    let slots = (0..).zip(slots).map(|(place, slot)| slot.hash(place));
    slots.fold(StateHash::slot(u32::MAX, &grid), StateHash::combine)
}

impl Field3 {
    /// Makes the ground from its formula. This is work for a loading screen: about 0.1 seconds for a field of 256 by
    /// 64 by 256 samples on a fast computer, several times that on a slow phone.
    pub fn new(def: FieldDef3) -> Result<Field3, FieldError3> {
        let corner = def.corner()?;
        let [nx, ny, nz] = def.samples.map(|n| n as usize / SIDE);
        let count = nx * ny * nz;
        let chunk = |i: usize| [i % nx, i / nx % ny, i / nx / ny];
        let (most, mut room) = (FieldDef3::MOST_BASE_CHUNKS as usize, Vec::new());
        // A surface within a cell of a chunk's middle is certain to be stored. Counting those first refuses a field
        // that is far too large at once, not after a second of work.
        let certain = (0..count).filter(|i| {
            let (d, _) = def
                .base
                .sample(place(&def, corner, middle(chunk(*i))), &mut room);
            d.abs() < def.cell.size()
        });
        if certain.count() > most {
            return Err(FieldError3::BaseChunks);
        }
        let (mut slots, mut stored) = (Vec::with_capacity(count), 0);
        for i in 0..count {
            let slot = bake(&def, corner, chunk(i), &mut room);
            stored += usize::from(matches!(slot, Slot::Stored(_)));
            if stored > most {
                return Err(FieldError3::BaseChunks);
            }
            slots.push(slot);
        }
        let base = Arc::new(Base {
            hash: base_hash(&def, corner, &slots),
            def,
            corner,
            slots,
        });
        let edits = BTreeMap::new();
        let sum = StateHash::default();
        Ok(Field3 { base, edits, sum })
    }

    pub(crate) fn slot(&self, chunk: u32) -> &Slot {
        self.edits
            .get(&chunk)
            .unwrap_or(&self.base.slots[chunk as usize])
    }

    /// A hash of the ground: equal for equal fields, on every platform, whatever way they were dug. It costs the same
    /// however large the field is, so a state can hash it every tick.
    pub fn hash(&self) -> StateHash {
        let StateHash { a, b } = self.base.hash;
        StateHash::slot(self.edits.len() as u32, &[a, b, self.sum.a, self.sum.b])
    }

    /// Puts `slot` at `chunk`. One that is as the formula made it is no longer an edit.
    pub(crate) fn put(&mut self, chunk: u32, slot: Slot) {
        if let Some(old) = self.edits.remove(&chunk) {
            let StateHash { a, b } = old.hash(chunk);
            let less = StateHash {
                a: a.wrapping_neg(),
                b: b.wrapping_neg(),
            };
            self.sum = self.sum.combine(less);
        }
        if slot != self.base.slots[chunk as usize] {
            self.sum = self.sum.combine(slot.hash(chunk));
            self.edits.insert(chunk, slot);
        }
    }

    /// How many chunks edits have changed, out of `edited_chunks`.
    pub fn edited_chunks(&self) -> u32 {
        self.edits.len() as u32
    }

    /// What the field was made from.
    pub fn def(&self) -> &FieldDef3 {
        &self.base.def
    }

    /// The box that the ground is in: from its first sample to its last.
    pub fn bounds(&self) -> Aabb3 {
        let (shift, corner) = (self.base.def.cell.shift(), self.base.corner);
        let [x, y, z] = self.base.def.samples.map(|n| Fx((n as i32 - 1) << shift));
        Aabb3 {
            min: corner,
            max: corner.add_sat(Vec3Fx::new(x, y, z)),
        }
    }

    /// The distance in 64ths of a cell, at most 127 either way, and the material at one point of the grid. `None`
    /// outside.
    pub fn sample(&self, at: [i32; 3]) -> Option<(i8, u8)> {
        let samples = self.base.def.samples;
        if (0..3).any(|i| at[i] < 0 || at[i] >= samples[i] as i32) {
            return None;
        }
        let [x, y, z] = at.map(|v| v as usize);
        let [nx, ny, _] = samples.map(|n| n as usize / SIDE);
        let chunk = x / SIDE + nx * (y / SIDE + ny * (z / SIDE));
        Some(self.slot(chunk as u32).sample(index(x, y, z)))
    }

    /// The cell that holds `p`, and how far along it `p` lies on each axis.
    pub(crate) fn cell(&self, p: Vec3Fx) -> ([i32; 3], [i64; 3]) {
        let (from, shift) = (p.sub_sat(self.base.corner), self.base.def.cell.shift());
        let raw = [from.x.0, from.y.0, from.z.0];
        (
            raw.map(|v| v >> shift),
            raw.map(|v| i64::from(v & ((1 << shift) - 1))),
        )
    }

    /// How far `p` is from the surface, below zero inside. The field keeps distances up to just under two cells, so a
    /// larger one reads as that, and so does every point outside the field.
    pub fn distance(&self, p: Vec3Fx) -> Fx {
        let (cell, along) = self.cell(p);
        let shift = self.base.def.cell.shift();
        let mut d = [i64::from(FAR) << 16; 8];
        for (i, d) in d.iter_mut().enumerate() {
            let [x, y, z] = [i & 1, i >> 1 & 1, i >> 2].map(|v| v as i32);
            match self.sample([cell[0] + x, cell[1] + y, cell[2] + z]) {
                Some((near, _)) => *d = i64::from(near) << 16,
                None if along[0] * i64::from(x)
                    + along[1] * i64::from(y)
                    + along[2] * i64::from(z)
                    == 0 => {}
                None => return Fx(i32::from(FAR) << (shift - 6)),
            }
        }
        let between = |a: i64, b: i64, axis: usize| a + (((b - a) * along[axis]) >> shift);
        let x = [0, 2, 4, 6].map(|i| between(d[i], d[i + 1], 0));
        let y = [0, 2].map(|i| between(x[i], x[i + 1], 1));
        Fx((between(y[0], y[1], 2) >> (22 - shift)) as i32)
    }

    /// What `p` is made of, from the nearest point of the grid. `None` in the air and outside.
    pub fn material_at(&self, p: Vec3Fx) -> Option<u8> {
        let (cell, along) = self.cell(p);
        let half = 1i64 << (self.base.def.cell.shift() - 1);
        let near = [0, 1, 2].map(|i| cell[i] + i32::from(along[i] >= half));
        self.sample(near).filter(|(d, _)| *d < 0).map(|(_, m)| m)
    }
}
