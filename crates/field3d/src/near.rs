//! The triangles near a place, for bodies that touch the ground: the same ones as [`Field3::surface`] gives, but only
//! those in a box, with what a contact needs to know of each.

use crate::chunk::{SIDE, Slot, index};
use crate::field::Field3;
use crate::surface::{area, around, cut, point_in_cell};
use alloc::vec::Vec;
use fixed::{Aabb3, Fx, Vec3Fx};
use geom3d::triangle_normal;

/// A triangle of the surface of a [`Field3`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldTri3 {
    /// In metres from the zero point of the world, counterclockwise seen from outside.
    pub points: [Vec3Fx; 3],
    /// One long, out of the ground.
    pub normal: Vec3Fx,
    /// Whether the surface goes on past the side from each point to the next, and turns by less than a right angle
    /// there. A body that slides over such a side must not catch on it.
    pub shared: [bool; 3],
}

/// The most cells each way that are looked at in one go, so that a place in them fits into 21 bits.
const MOST: i32 = 24;
/// Samples read before the first cell and after the last: for the triangles next to those in the box, and their points.
const BEFORE: i32 = 2;
const AFTER: i32 = 3;

pub(crate) fn vec([x, y, z]: [i32; 3]) -> Vec3Fx {
    Vec3Fx::new(Fx(x), Fx(y), Fx(z))
}

/// The distances in a box of samples.
pub(crate) struct Patch {
    size: [usize; 3],
    pub(crate) distance: Vec<i8>,
}

impl Patch {
    pub(crate) fn at(&self, [x, y, z]: [usize; 3]) -> usize {
        x + self.size[0] * (y + self.size[1] * z)
    }

    /// The point of a cell, in raw units from the lowest sample of the patch.
    pub(crate) fn point(&self, cell: [usize; 3], cell_shift: u32) -> Vec3Fx {
        let first = self.at(cell);
        let (up, back) = (self.size[0], self.size[0] * self.size[1]);
        let d = [0, 1, 2, 3, 4, 5, 6, 7].map(|i| {
            let i = first + (i & 1) + (i >> 1 & 1) * up + (i >> 2) * back;
            i32::from(self.distance[i])
        });
        let along = point_in_cell(d);
        vec([0, 1, 2].map(|i| (((cell[i] as i32) << 16) + along[i]) >> (16 - cell_shift)))
    }
}

impl Field3 {
    /// The distances at the samples from `low` to `high`. `None` if the surface does not pass between them.
    pub(crate) fn patch(&self, low: [i32; 3], high: [i32; 3]) -> Option<Patch> {
        let size = [0, 1, 2].map(|i| (high[i] - low[i] + 1) as usize);
        let chunks = [0, 1, 2].map(|i| low[i] as usize / SIDE..=high[i] as usize / SIDE);
        let [xs, ys, zs] = &chunks;
        let slots = || {
            let rows = zs.clone().flat_map(|z| ys.clone().map(move |y| (y, z)));
            let places = rows.flat_map(|(y, z)| xs.clone().map(move |x| [x, y, z]));
            places.map(|at| (at, self.slot(self.place_of(at))))
        };
        let mut all = slots().map(|(_, slot)| slot);
        if all.clone().all(|s| matches!(s, Slot::Air)) || all.all(|s| matches!(s, Slot::Solid(_))) {
            return None;
        }
        let distance = alloc::vec![0; size[0] * size[1] * size[2]];
        let mut patch = Patch { size, distance };
        let (mut air, mut solid) = (false, false);
        for (chunk, slot) in slots() {
            let first = [0, 1, 2].map(|i| (low[i] as usize).max(chunk[i] * SIDE));
            let last = [0, 1, 2].map(|i| (high[i] as usize).min(chunk[i] * SIDE + SIDE - 1));
            let row = last[0] - first[0] + 1;
            for z in first[2]..=last[2] {
                for y in first[1]..=last[1] {
                    let from = [first[0], y, z];
                    let to = patch.at([0, 1, 2].map(|i| from[i] - low[i] as usize));
                    let to = &mut patch.distance[to..to + row];
                    if let Slot::Stored(chunk) = slot {
                        let from = index(first[0], y, z);
                        to.copy_from_slice(&chunk.distance[from..from + row]);
                    } else {
                        to.fill(slot.sample(0).0);
                    }
                    air |= to.iter().any(|d| *d >= 0);
                    solid |= to.iter().any(|d| *d < 0);
                }
            }
        }
        (air && solid).then_some(patch)
    }

    /// Adds every triangle of the surface whose own box touches `bounds` to `out`. The order depends only on the
    /// ground and on `bounds`.
    pub fn triangles_in(&self, bounds: Aabb3, out: &mut Vec<FieldTri3>) {
        self.in_parts(bounds, 1, out);
    }

    /// As [`Field3::triangles_in`], in about half the time, without a look at the triangles beside each: no side is
    /// marked as shared.
    pub fn faces_in(&self, bounds: Aabb3, out: &mut Vec<FieldTri3>) {
        self.in_parts(bounds, 0, out);
    }

    /// `beside` is how many triangles past those in the box are looked at for the sides that they share.
    fn in_parts(&self, bounds: Aabb3, beside: i32, out: &mut Vec<FieldTri3>) {
        if !bounds.overlaps(self.bounds()) {
            return;
        }
        let (shift, corner) = (self.base.def.cell.shift(), self.base.corner);
        let cells = self.base.def.samples.map(|n| n as i32 - 1);
        let raw = |v: Vec3Fx| [v.x, v.y, v.z].map(|c| i64::from(c.0));
        let (min, max, from) = (raw(bounds.min), raw(bounds.max), raw(corner));
        let cell =
            |i: usize, at: i64| ((at - from[i]) >> shift).clamp(0, i64::from(cells[i] - 1)) as i32;
        // A point can lie on the far side of its cell, so the cell before counts from its last place on.
        let low = [0, 1, 2].map(|i| cell(i, min[i] - 1));
        let high = [0, 1, 2].map(|i| cell(i, max[i]));
        let step = MOST as usize;
        for z in (low[2]..=high[2]).step_by(step) {
            for y in (low[1]..=high[1]).step_by(step) {
                for x in (low[0]..=high[0]).step_by(step) {
                    let first = [x, y, z];
                    let last = [0, 1, 2].map(|i| (first[i] + MOST - 1).min(high[i]));
                    self.triangles_of([first, last, high], beside, bounds, out);
                }
            }
        }
    }

    /// The triangles in `bounds` around the sides that begin at the samples of the cells from `first` to `last`, and
    /// at those past `end`, the last of the whole box.
    fn triangles_of(
        &self,
        [first, last, end]: [[i32; 3]; 3],
        beside: i32,
        bounds: Aabb3,
        out: &mut Vec<FieldTri3>,
    ) {
        let (shift, corner) = (self.base.def.cell.shift(), self.base.corner);
        let samples = self.base.def.samples.map(|n| n as i32);
        let low = first.map(|v| (v - BEFORE).max(0));
        let high = [0, 1, 2].map(|i| (last[i] + AFTER).min(samples[i] - 1));
        let Some(patch) = self.patch(low, high) else {
            return;
        };
        let corner = corner.add_sat(vec(low.map(|v| v << shift)));
        let mut found: Vec<([Vec3Fx; 3], [i64; 3], bool)> = Vec::new();
        let mut points: Vec<Option<Vec3Fx>> = alloc::vec![None; patch.distance.len()];
        let steps = [1, patch.size[0], patch.size[0] * patch.size[1]];
        // One more than the triangles in the box: those that share a side with them.
        let from = [0, 1, 2].map(|i| (first[i] - beside).max(0) - low[i]);
        let to = [0, 1, 2].map(|i| (last[i] + 1 + beside).min(samples[i] - 1) - low[i]);
        for z in from[2]..=to[2] {
            for y in from[1]..=to[1] {
                let row = patch.at([0, y as usize, z as usize]);
                for x in from[0]..=to[0] {
                    let (at, i) = ([x, y, z], row + x as usize);
                    let solid = patch.distance[i] < 0;
                    let sample = [0, 1, 2].map(|k| at[k] + low[k]);
                    // Each square belongs to one part of a large box.
                    let own = (0..3).all(|k| {
                        sample[k] >= first[k] && (sample[k] <= last[k] || last[k] == end[k])
                    });
                    for (axis, step) in steps.into_iter().enumerate() {
                        // The other end of the side and the four cells around it must be in the field.
                        let there =
                            |k: usize| sample[k] + 1 < samples[k] && (k == axis || sample[k] > 0);
                        if !(0..3).all(there) || (patch.distance[i + step] < 0) == solid {
                            continue;
                        }
                        let square = around(at.map(|v| v as usize), axis).map(|cell| {
                            *points[patch.at(cell)].get_or_insert_with(|| patch.point(cell, shift))
                        });
                        let with_area = cut(square, solid).map(|tri| (tri, area(tri), own));
                        found.extend(with_area.into_iter().filter(|tri| tri.1 != [0; 3]));
                    }
                }
            }
        }
        let key = |p: Vec3Fx| p.x.0 as u64 | (p.y.0 as u64) << 21 | (p.z.0 as u64) << 42;
        let mut sides = Vec::with_capacity(beside as usize * 3 * found.len());
        for (i, (tri, _, _)) in found.iter().enumerate().filter(|_| beside > 0) {
            let [a, b, c] = tri.map(key);
            for (side, (a, b)) in [(a, b), (b, c), (c, a)].into_iter().enumerate() {
                sides.push(((a.min(b), a.max(b)), i as u32, side));
            }
        }
        sides.sort_unstable();
        let mut shared = alloc::vec![[false; 3]; found.len()];
        for group in sides.chunk_by(|a, b| a.0 == b.0) {
            for &(_, i, side) in group {
                shared[i as usize][side] = group.iter().any(|&(_, other, _)| {
                    let (a, b) = (found[i as usize].1, found[other as usize].1);
                    let dot = |k: usize| i128::from(a[k]) * i128::from(b[k]);
                    other != i && dot(0) + dot(1) + dot(2) > 0
                });
            }
        }
        for ((tri, _, own), shared) in found.into_iter().zip(shared) {
            let points = tri.map(|p| corner.add_sat(p));
            if own
                && Aabb3::from_points(&points).is_some_and(|b| b.overlaps(bounds))
                && let Some(normal) = triangle_normal(points)
            {
                out.push(FieldTri3 {
                    points,
                    normal,
                    shared,
                });
            }
        }
    }
}
