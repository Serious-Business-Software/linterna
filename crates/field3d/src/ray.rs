//! Rays against the ground.

use crate::chunk::{SIDE, Slot};
use crate::field::Field3;
use crate::near::vec;
use crate::surface::{around, cut};
use fixed::{Ray3, RayHit3, Vec3Fx};
use geom3d::{ray_triangle, triangle_normal};

impl Field3 {
    /// Where a ray first meets the surface, from either side. It meets the same triangles that are drawn and that
    /// bodies stand on.
    pub fn raycast(&self, ray: Ray3) -> Option<RayHit3> {
        let start = ray.intersect_aabb(self.bounds())?;
        let (shift, corner) = (self.base.def.cell.shift(), self.base.corner);
        let raw = |v: Vec3Fx| [v.x, v.y, v.z].map(|c| i64::from(c.0));
        let (from, zero) = (raw(ray.origin), raw(corner));
        let from = [0, 1, 2].map(|i| from[i] - zero[i]);
        let dir = ray.dir_q30.map(i64::from);
        let cells = self.base.def.samples.map(|n| n as i32 - 1);
        // The cell on each axis after going `t`, kept between two others.
        let cell_at = |t: i64, i: usize, low: i32, high: i32| {
            let at = (from[i] + ((dir[i] * t) >> 30)) >> shift;
            at.clamp(i64::from(low), i64::from(high)) as i32
        };
        let mut cell = [0, 1, 2].map(|i| cell_at(i64::from(start.toi.0), i, 0, cells[i] - 1));
        let mut best: Option<RayHit3> = None;
        loop {
            // The cells that are passed at once: all whose samples lie in this chunk, if those are all the same.
            let (mut low, mut high) = (cell, cell);
            let side = SIDE as i32;
            let same = cell.iter().all(|c| c % side < side - 1)
                && !matches!(
                    self.slot(self.place_of(cell.map(|c| c as usize / SIDE))),
                    Slot::Stored(_)
                );
            if same {
                low = cell.map(|c| c - c % side);
                high = low.map(|c| c + side - 2);
            } else {
                self.meet_cell(cell, ray, &mut best);
            }
            let leave = (0..3).filter(|i| dir[*i] != 0).map(|i| {
                let side = if dir[i] > 0 { high[i] + 1 } else { low[i] };
                ((((i64::from(side) << shift) - from[i]) << 30) / dir[i], i)
            });
            let (t, axis) = leave.min()?;
            if t > i64::from(ray.max_dist.0) || best.is_some_and(|hit| i64::from(hit.toi.0) <= t) {
                return best;
            }
            if same {
                cell = [0, 1, 2].map(|i| cell_at(t, i, low[i], high[i]));
            }
            cell[axis] = if dir[axis] > 0 {
                high[axis] + 1
            } else {
                low[axis] - 1
            };
            if cell[axis] < 0 || cell[axis] >= cells[axis] {
                return best;
            }
        }
    }

    /// Tests a ray against the squares around the twelve sides of a cell: all the surface that can be in it.
    fn meet_cell(&self, cell: [i32; 3], ray: Ray3, best: &mut Option<RayHit3>) {
        let samples = self.base.def.samples.map(|n| n as i32);
        if self.patch(cell, cell.map(|c| c + 1)).is_none() {
            return;
        }
        let low = cell.map(|c| (c - 1).max(0));
        let high = [0, 1, 2].map(|i| (cell[i] + 2).min(samples[i] - 1));
        let Some(patch) = self.patch(low, high) else {
            return;
        };
        let (shift, corner) = (self.base.def.cell.shift(), self.base.corner);
        let corner = corner.add_sat(vec(low.map(|v| v << shift)));
        for (axis, turn) in (0..12).map(|i| (i / 4, [i as i32 & 1, i as i32 >> 1 & 1])) {
            let mut at = cell;
            at[(axis + 1) % 3] += turn[0];
            at[(axis + 2) % 3] += turn[1];
            // All four cells around the side must be in the field.
            if (1..3).any(|i| {
                at[(axis + i) % 3] == 0 || at[(axis + i) % 3] + 1 == samples[(axis + i) % 3]
            }) {
                continue;
            }
            let place = [0, 1, 2].map(|i| (at[i] - low[i]) as usize);
            let mut end = place;
            end[axis] += 1;
            let [solid, end] = [place, end].map(|p| patch.distance[patch.at(p)] < 0);
            if solid == end {
                continue;
            }
            let square = around(place, axis).map(|c| patch.point(c, shift));
            for tri in cut(square, solid) {
                let tri = tri.map(|p| corner.add_sat(p));
                let hit = triangle_normal(tri).and_then(|normal| ray_triangle(ray, tri, normal));
                if let Some(hit) = hit
                    && best.is_none_or(|b| hit.toi < b.toi)
                {
                    *best = Some(hit);
                }
            }
        }
    }

    /// What the ground is made of at a point on its surface, such as one that a ray or a body touched: the material of
    /// the nearest point of the grid that is in the ground. `None` if there is none within two cells.
    pub fn material_near(&self, p: Vec3Fx) -> Option<u8> {
        let (cell, along) = self.cell(p);
        let around = (0..64).map(|i| [i % 4 - 1, i / 4 % 4 - 1, i / 16 - 1]);
        let solid = around.filter_map(|by| {
            let (_, material) = self
                .sample([0, 1, 2].map(|i| cell[i] + by[i]))
                .filter(|(d, _)| *d < 0)?;
            let off = |i: usize| (i64::from(by[i]) << self.base.def.cell.shift()) - along[i];
            Some(([0, 1, 2].map(|i| off(i) * off(i)).iter().sum(), material))
        });
        solid.min_by_key(|(far, _): &(i64, u8)| *far).map(|s| s.1)
    }
}
