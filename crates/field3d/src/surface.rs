//! The surface of a field as triangles, by surface nets: a point in every cell that the surface passes through, and a
//! square around every side of a cell that crosses it.
//!
//! The order of points and triangles, the rounding and which triangles are left out are part of the format. Pinned
//! hashes hold them, because a simulation may stand on these triangles.

use crate::chunk::{FAR, SIDE, Slot, index};
use crate::field::Field3;
use alloc::vec::Vec;
use fixed::{Fx, Vec3Fx};

/// The surface in one block of a field: 16 cells a side, the same place as a chunk of samples.
///
/// A block also has the points in the last layer of cells of the blocks before it, which its triangles need, so that
/// blocks side by side close without a gap.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Surface3 {
    /// In metres from the block's lowest corner, see [`Field3::block_corner`].
    pub points: Vec<Vec3Fx>,
    /// One for each point, one long, pointing out of the ground.
    pub normals: Vec<Vec3Fx>,
    /// One for each point.
    pub materials: Vec<u8>,
    /// Places in `points`, counterclockwise seen from outside. Each has an area.
    pub triangles: Vec<[u32; 3]>,
}

/// Samples and cells a side: one layer before the block, and one after it.
const N: usize = SIDE + 2;
const CELLS: usize = N - 1;
const NONE: u32 = u32::MAX;

struct Samples {
    distance: [i8; N * N * N],
    material: [u8; N * N * N],
}

fn at(x: usize, y: usize, z: usize) -> usize {
    x + N * (y + N * z)
}

/// Twice the area of a triangle is not zero.
fn has_area([a, b, c]: [Vec3Fx; 3]) -> bool {
    let to = |p: Vec3Fx| [p.x.0 - a.x.0, p.y.0 - a.y.0, p.z.0 - a.z.0].map(i64::from);
    let ([ux, uy, uz], [vx, vy, vz]) = (to(b), to(c));
    (uy * vz, uz * vx, ux * vy) != (uz * vy, ux * vz, uy * vx)
}

impl Field3 {
    /// How many blocks the surface comes in each way.
    pub fn blocks(&self) -> [u32; 3] {
        self.base.def.samples.map(|n| n / SIDE as u32)
    }

    /// The lowest corner of a block, in metres from the zero point of the world.
    pub fn block_corner(&self, block: [u32; 3]) -> Vec3Fx {
        let corner = self.base.corner;
        let [x, y, z] = block.map(|b| Fx((b as i32) << (self.base.def.cell.shift() + 4)));
        corner.add_sat(Vec3Fx::new(x, y, z))
    }

    /// The samples a block reads. `None` if none of them is near a surface.
    fn gather(&self, block: [usize; 3]) -> Option<Samples> {
        let blocks = self.blocks().map(|n| n as usize);
        let mut samples = Samples {
            distance: [FAR; N * N * N],
            material: [0; N * N * N],
        };
        let (mut air, mut solid) = (false, false);
        // The three chunks an axis touches: where each begins to be read, how much of it, and where that goes.
        let parts = [(SIDE - 1, 1, 0), (0, SIDE, 1), (0, 1, N - 1)];
        for i in 0..27 {
            let which = [i % 3, i / 3 % 3, i / 9];
            let chunk = [0, 1, 2].map(|k| (block[k] + which[k]).wrapping_sub(1));
            if (0..3).any(|k| chunk[k] >= blocks[k]) {
                continue;
            }
            let slot = self.slot(self.place_of(chunk));
            air |= !matches!(slot, Slot::Solid(_));
            solid |= !matches!(slot, Slot::Air);
            let [(fx, nx, tx), (fy, ny, ty), (fz, nz, tz)] = which.map(|w| parts[w]);
            for (y, z) in (0..nz).flat_map(|z| (0..ny).map(move |y| (y, z))) {
                let (from, to) = (index(fx, fy + y, fz + z), at(tx, ty + y, tz + z));
                match slot {
                    Slot::Stored(chunk) => {
                        samples.distance[to..to + nx]
                            .copy_from_slice(&chunk.distance[from..from + nx]);
                        samples.material[to..to + nx]
                            .copy_from_slice(&chunk.material[from..from + nx]);
                    }
                    _ => {
                        let (distance, material) = slot.sample(0);
                        samples.distance[to..to + nx].fill(distance);
                        samples.material[to..to + nx].fill(material);
                    }
                }
            }
        }
        (air && solid).then_some(samples)
    }

    /// The triangles of one block. The surface ends open where the field does.
    pub fn surface(&self, block: [u32; 3]) -> Surface3 {
        let mut out = Surface3::default();
        if (0..3).any(|i| block[i] >= self.blocks()[i]) {
            return out;
        }
        let Some(samples) = self.gather(block.map(|b| b as usize)) else {
            return out;
        };
        // Cells exist only between two samples of the field.
        let first = block.map(|b| usize::from(b == 0));
        let end = [0, 1, 2].map(|i| CELLS - usize::from(block[i] + 1 == self.blocks()[i]));
        let mut points = [NONE; CELLS * CELLS * CELLS];
        let cell = |[x, y, z]: [usize; 3]| x + CELLS * (y + CELLS * z);
        // Whether each sample is in the ground, a row of them in one number, so that whole rows are passed at once.
        let mut rows = [0u32; N * N];
        for (row, distances) in rows.iter_mut().zip(samples.distance.as_chunks::<N>().0) {
            *row = (0..N).fold(0, |bits, x| bits | u32::from(distances[x] < 0) << x);
        }
        let bits = |mut row: u32| {
            core::iter::from_fn(move || {
                let x = row.trailing_zeros();
                row &= row.wrapping_sub(1);
                (x < 32).then_some(x as usize)
            })
        };
        let within = (1 << end[0]) - (1 << first[0]);
        for z in first[2]..end[2] {
            for y in first[1]..end[1] {
                let four =
                    [(y, z), (y + 1, z), (y, z + 1), (y + 1, z + 1)].map(|(y, z)| rows[y + N * z]);
                let any = four.iter().fold(0, |a, b| a | b);
                let all = four.iter().fold(u32::MAX, |a, b| a & b);
                for x in bits((any | any >> 1) & !(all & all >> 1) & within) {
                    points[cell([x, y, z])] = out.points.len() as u32;
                    out.point(&samples, [x, y, z], self.base.def.cell.shift());
                }
            }
        }
        for z in 1..CELLS {
            for y in 1..CELLS {
                let row = rows[y + N * z];
                let next = [row >> 1, rows[y + 1 + N * z], rows[y + N * (z + 1)]].map(|n| n ^ row);
                for x in bits((next[0] | next[1] | next[2]) & ((1 << CELLS) - 2)) {
                    for axis in (0..3).filter(|axis| next[*axis] >> x & 1 == 1) {
                        let around = [[0, 0], [1, 0], [1, 1], [0, 1]].map(|[u, w]| {
                            let mut c = [x, y, z];
                            c[(axis + 1) % 3] -= u;
                            c[(axis + 2) % 3] -= w;
                            points[cell(c)]
                        });
                        out.square(around, row >> x & 1 == 1);
                    }
                }
            }
        }
        out
    }
}

impl Surface3 {
    /// Adds the point of a cell that the surface passes through.
    fn point(&mut self, samples: &Samples, [x, y, z]: [usize; 3], cell_shift: u32) {
        let corners =
            [0, 1, 2, 3, 4, 5, 6, 7].map(|i| at(x + (i & 1), y + (i >> 1 & 1), z + (i >> 2)));
        let d = corners.map(|i| i32::from(samples.distance[i]));
        // The middle of all places where a side of the cell crosses the surface, in 65,536ths of the cell.
        let (mut sum, mut count) = ([0i32; 3], 0);
        for a in 0..8usize {
            for axis in 0..3 {
                let b = a | 1 << axis;
                if a == b || (d[a] < 0) == (d[b] < 0) {
                    continue;
                }
                for (i, sum) in sum.iter_mut().enumerate() {
                    *sum += ((a >> i & 1) as i32) << 16;
                }
                sum[axis] += (d[a] << 16) / (d[a] - d[b]);
                count += 1;
            }
        }
        let along = sum.map(|v| v / count);
        // How the distance changes along each axis, blended over the cell.
        let slope = |axis: usize| {
            let (u, w) = ((axis + 1) % 3, (axis + 2) % 3);
            let side = |i: usize| i64::from(d[i | 1 << axis] - d[i]) << 8;
            let blend = |a: i64, b: i64, t: i32| a + (((b - a) * i64::from(t)) >> 16);
            let low = blend(side(0), side(1 << u), along[u]);
            let high = blend(side(1 << w), side(1 << u | 1 << w), along[u]);
            blend(low, high, along[w])
        };
        let slope = [slope(0), slope(1), slope(2)];
        let long = slope
            .iter()
            .map(|v| (v * v) as u64)
            .sum::<u64>()
            .isqrt()
            .max(1) as i64;
        let [nx, ny, nz] = slope.map(|v| Fx(((v << 16) / long) as i32));
        // Of the corners in the ground, the one nearest to the surface.
        let nearest = (0..8)
            .filter(|i| d[*i] < 0)
            .max_by_key(|i| (d[*i], 8 - *i))
            .unwrap_or(0);
        let place =
            |i: usize, c: usize| Fx((((c as i32 - 1) << 16) + along[i]) >> (16 - cell_shift));
        self.points
            .push(Vec3Fx::new(place(0, x), place(1, y), place(2, z)));
        self.normals.push(Vec3Fx::new(nx, ny, nz));
        self.materials.push(samples.material[corners[nearest]]);
    }

    /// Adds the two triangles of a square, if all four of its cells exist.
    fn square(&mut self, [a, b, c, d]: [u32; 4], outward: bool) {
        if [a, b, c, d].contains(&NONE) {
            return;
        }
        for [i, j, k] in if outward {
            [[a, b, c], [a, c, d]]
        } else {
            [[a, c, b], [a, d, c]]
        } {
            // Where the surface passes exactly through a sample, points can fall together.
            if has_area([i, j, k].map(|p| self.points[p as usize])) {
                self.triangles.push([i, j, k]);
            }
        }
    }
}
