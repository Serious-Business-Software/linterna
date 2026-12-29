//! [`Field3`]: ground as distances near its surface.

use crate::chunk::{Chunk, FAR, SAMPLES, SIDE, Slot, index};
use crate::def::{FieldDef3, FieldError3};
use crate::join::Sample;
use alloc::collections::BTreeMap;
use alloc::sync::Arc;
use alloc::vec::Vec;
use fixed::{Fx, Vec3Fx};

/// Ground made from a formula, kept as a distance and a material at each point of a grid. Cloning one is cheap: the
/// clones share what neither has changed.
///
/// All positions are metres from the zero point of the world. Outside the box of its samples a field is empty.
#[derive(Clone, PartialEq, Eq)]
pub struct Field3 {
    pub(crate) base: Arc<Base>,
    /// The chunks that differ from the base, by their place in its list.
    pub(crate) edits: BTreeMap<u32, Slot>,
}

/// What the formula made. It never changes.
#[derive(PartialEq, Eq)]
pub(crate) struct Base {
    pub def: FieldDef3,
    pub corner: Vec3Fx,
    pub slots: Vec<Slot>,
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

fn bake(def: &FieldDef3, corner: Vec3Fx, chunk: [usize; 3], room: &mut Vec<Sample>) -> Slot {
    let shift = def.cell.shift();
    let reach = REACH << (shift - 5);
    let (near, d) = def.base.near(place(def, corner, middle(chunk)), reach);
    // Two more cells, past which every distance is stored the same, and what rounding can add.
    let clear = reach + (2 << shift) + 4 + def.base.node_count() as i64;
    if i64::from(d.0) > clear {
        return Slot::Air;
    }
    if let (true, Some(material)) = (i64::from(d.0) < -clear, near.one_material()) {
        return Slot::Solid(material);
    }
    let (mut distance, mut material) = ([0i8; SAMPLES], [0u8; SAMPLES]);
    for z in 0..SIDE {
        for y in 0..SIDE {
            for x in 0..SIDE {
                let [cx, cy, cz] = chunk.map(|c| c * SIDE);
                let at = [cx + x, cy + y, cz + z].map(|v| 2 * v);
                let sample = near.sample(place(def, corner, at), room);
                let i = index(x, y, z);
                (distance[i], material[i]) = stored(sample, shift);
            }
        }
    }
    Slot::of(Chunk { distance, material })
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
        let base = Arc::new(Base { def, corner, slots });
        let edits = BTreeMap::new();
        Ok(Field3 { base, edits })
    }

    pub(crate) fn slot(&self, chunk: u32) -> &Slot {
        self.edits
            .get(&chunk)
            .unwrap_or(&self.base.slots[chunk as usize])
    }

    /// How many chunks edits have changed, out of `edited_chunks`.
    pub fn edited_chunks(&self) -> u32 {
        self.edits.len() as u32
    }

    /// What the field was made from.
    pub fn def(&self) -> &FieldDef3 {
        &self.base.def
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
    fn cell(&self, p: Vec3Fx) -> ([i32; 3], [i64; 3]) {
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
