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

/// Samples read before the block and after it. The cells of a block need one, and the normals at their corners another.
pub(crate) const MARGIN: usize = 2;
/// Samples and cells a side: one layer of cells before the block, and the block's own.
const N: usize = SIDE + 2 * MARGIN;
const CELLS: usize = SIDE + 1;
const NONE: u32 = u32::MAX;

struct Samples {
    distance: [i8; N * N * N],
    material: [u8; N * N * N],
    /// The first and the last sample each way that the field has.
    ends: [[usize; 2]; 3],
}

impl Samples {
    /// How the distance changes along each axis at a point on a side of its cell, from the samples on both sides of it.
    fn slope_on_side(
        &self,
        corners: [usize; 8],
        [x, y, z]: [usize; 3],
        along: [i32; 3],
    ) -> [i64; 3] {
        let blend = |a: i64, b: i64, t: i32| a + (((b - a) * i64::from(t)) >> 16);
        let mut slope = [0; 3];
        for (axis, slope) in slope.iter_mut().enumerate() {
            let (step, [first, last]) = ([1, N, N * N][axis], self.ends[axis]);
            let low = [x, y, z][axis];
            let across = |i: usize| {
                let c = low + (i >> axis & 1);
                let (before, after) = (usize::from(c > first), usize::from(c < last));
                let d = |i: usize| i64::from(self.distance[i]);
                let change = d(corners[i] + after * step) - d(corners[i] - before * step);
                change << (10 - before - after)
            };
            let row = |i: usize| blend(across(i), across(i | 1), along[0]);
            let side = |i: usize| blend(row(i), row(i | 2), along[1]);
            *slope = blend(side(0), side(4), along[2]);
        }
        slope
    }

    /// Copies samples side by side. Their number is known when this is compiled, so that each row is a move or two.
    #[inline]
    fn row<const M: usize>(&mut self, to: usize, slot: &Slot, from: usize) {
        let distance: &mut [i8; M] = self.distance[to..].first_chunk_mut().unwrap();
        let material: &mut [u8; M] = self.material[to..].first_chunk_mut().unwrap();
        if let Slot::Stored(chunk) = slot {
            *distance = *chunk.distance[from..].first_chunk().unwrap();
            *material = *chunk.material[from..].first_chunk().unwrap();
        } else {
            let (d, m) = slot.sample(0);
            (*distance, *material) = ([d; M], [m; M]);
        }
    }
}

fn at(x: usize, y: usize, z: usize) -> usize {
    x + N * (y + N * z)
}

/// The point of a cell that the surface passes through, in 65,536ths of the cell: the middle of all places where a side
/// of the cell crosses the surface. `d` holds the distances at its corners.
#[inline]
pub(crate) fn point_in_cell(d: [i32; 8]) -> [i32; 3] {
    let solid = (0..8).fold(0u32, |bits, i| bits | u32::from(d[i] < 0) << i);
    let (mut sum, mut count) = ([0i32; 3], 0);
    for (axis, low) in [0x55, 0x33, 0x0f].into_iter().enumerate() {
        // The corners from which a side goes along this axis to one on the other side of the surface.
        let mut crossed = (solid ^ solid >> (1 << axis)) & low;
        while crossed != 0 {
            let a = crossed.trailing_zeros() as usize;
            crossed &= crossed - 1;
            for (i, sum) in sum.iter_mut().enumerate() {
                *sum += ((a >> i & 1) as i32) << 16;
            }
            sum[axis] += (d[a] << 16) / (d[a] - d[a | 1 << axis]);
            count += 1;
        }
    }
    sum.map(|v| v / count)
}

/// The two triangles of the square around a side of a cell. `outward` if the ground is at the low end of the side.
pub(crate) fn cut<T: Copy>([a, b, c, d]: [T; 4], outward: bool) -> [[T; 3]; 2] {
    if outward {
        [[a, b, c], [a, c, d]]
    } else {
        [[a, c, b], [a, d, c]]
    }
}

/// The four cells around the side that goes along `axis` from the sample `at`, as [`cut`] takes them.
pub(crate) fn around(at: [usize; 3], axis: usize) -> [[usize; 3]; 4] {
    [[0, 0], [1, 0], [1, 1], [0, 1]].map(|[u, w]| {
        let mut cell = at;
        cell[(axis + 1) % 3] -= u;
        cell[(axis + 2) % 3] -= w;
        cell
    })
}

/// Twice the area of a triangle, as a vector out of its front. Zero if it has none.
pub(crate) fn area([a, b, c]: [Vec3Fx; 3]) -> [i64; 3] {
    let to = |p: Vec3Fx| [p.x.0 - a.x.0, p.y.0 - a.y.0, p.z.0 - a.z.0].map(i64::from);
    let ([ux, uy, uz], [vx, vy, vz]) = (to(b), to(c));
    [uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx]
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
            ends: [0, 1, 2].map(|k| {
                let last = block[k] + 1 == blocks[k];
                let first = if block[k] == 0 { MARGIN } else { 0 };
                [first, if last { N - 1 - MARGIN } else { N - 1 }]
            }),
        };
        let (mut air, mut solid) = (false, false);
        // The three chunks an axis touches: where each begins to be read, how much of it, and where that goes.
        let parts = [
            (SIDE - MARGIN, MARGIN, 0),
            (0, SIDE, MARGIN),
            (0, MARGIN, N - MARGIN),
        ];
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
                if nx == SIDE {
                    samples.row::<SIDE>(to, slot, from);
                } else {
                    samples.row::<MARGIN>(to, slot, from);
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
        let first = samples.ends.map(|[first, _]| first.max(MARGIN - 1));
        let end = samples.ends.map(|[_, last]| last.min(MARGIN + SIDE));
        let mut points = [NONE; CELLS * CELLS * CELLS];
        let cell = |[x, y, z]: [usize; 3]| x - 1 + CELLS * (y - 1 + CELLS * (z - 1));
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
        for z in MARGIN..MARGIN + SIDE {
            for y in MARGIN..MARGIN + SIDE {
                let row = rows[y + N * z];
                let next = [row >> 1, rows[y + 1 + N * z], rows[y + N * (z + 1)]].map(|n| n ^ row);
                for x in bits((next[0] | next[1] | next[2]) & (((1 << SIDE) - 1) << MARGIN)) {
                    for axis in (0..3).filter(|axis| next[*axis] >> x & 1 == 1) {
                        let square = around([x, y, z], axis).map(|c| points[cell(c)]);
                        out.square(square, row >> x & 1 == 1);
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
        let along = point_in_cell(d);
        let blend = |a: i64, b: i64, t: i32| a + (((b - a) * i64::from(t)) >> 16);
        let on_side = along.iter().any(|t| *t & 0xffff == 0);
        let slope = if on_side {
            samples.slope_on_side(corners, [x, y, z], along)
        } else {
            // How the distance changes along each axis, blended over the cell.
            [0, 1, 2].map(|axis: usize| {
                let (u, w) = ((axis + 1) % 3, (axis + 2) % 3);
                let side = |i: usize| i64::from(d[i | 1 << axis] - d[i]) << 8;
                let low = blend(side(0), side(1 << u), along[u]);
                let high = blend(side(1 << w), side(1 << u | 1 << w), along[u]);
                blend(low, high, along[w])
            })
        };
        let long = slope
            .iter()
            .map(|v| (v * v) as u64)
            .sum::<u64>()
            .isqrt()
            .max(1) as i64;
        let [nx, ny, nz] = slope.map(|v| Fx(((v << 16) / long) as i32));
        // Of the samples in the ground around the point, the one nearest to the surface. A point on a side of its cell
        // asks the cells on both sides, so that points that fall together are made of the same.
        let around = |i: usize| {
            let low = [x, y, z][i];
            let before = usize::from(along[i] == 0 && low > samples.ends[i][0]);
            let after = usize::from(along[i] == 1 << 16 && low + 1 < samples.ends[i][1]);
            low - before..low + 2 + after
        };
        let (mut nearest, mut material) = (i8::MIN, 0);
        for z in around(2) {
            for y in around(1) {
                for i in around(0).map(|x| at(x, y, z)) {
                    if samples.distance[i] < 0 && samples.distance[i] > nearest {
                        (nearest, material) = (samples.distance[i], samples.material[i]);
                    }
                }
            }
        }
        let place = |i: usize, c: usize| {
            Fx((((c as i32 - MARGIN as i32) << 16) + along[i]) >> (16 - cell_shift))
        };
        self.points
            .push(Vec3Fx::new(place(0, x), place(1, y), place(2, z)));
        self.normals.push(Vec3Fx::new(nx, ny, nz));
        self.materials.push(material);
    }

    /// Adds the two triangles of a square, if all four of its cells exist.
    fn square(&mut self, cells: [u32; 4], outward: bool) {
        if cells.contains(&NONE) {
            return;
        }
        for triangle in cut(cells, outward) {
            // Where the surface passes exactly through a sample, points can fall together.
            if area(triangle.map(|p| self.points[p as usize])) != [0; 3] {
                self.triangles.push(triangle);
            }
        }
    }
}
