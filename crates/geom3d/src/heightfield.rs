use crate::gjk::{cross, norm_q30, raw, sub, vec3_q30};
use crate::shapes::{Contact3, Convex3};
use crate::tri::{Geom3dError, convex_vs_triangle, ray_triangle};
use fixed::{Aabb3, Affine3, Fx, QuatFx, Ray3, RayHit3, Vec3Fx};
use std::ops::RangeInclusive;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeightField3 {
    cols: usize,
    rows: usize,
    cell_size: Fx,
    heights: Vec<Fx>,
    positive_z: bool,
    min_y: Fx,
    max_y: Fx,
}

impl HeightField3 {
    /// Creates a height field whose rows advance toward negative Z.
    pub fn new(
        cols: usize,
        rows: usize,
        cell_size: Fx,
        heights: Vec<Fx>,
    ) -> Result<Self, Geom3dError> {
        if cols < 2
            || rows < 2
            || cell_size <= Fx::ZERO
            || cols.checked_mul(rows) != Some(heights.len())
        {
            return Err(Geom3dError::InvalidGrid);
        }
        let (mut min_y, mut max_y) = (heights[0], heights[0]);
        for &h in &heights[1..] {
            min_y = min_y.min(h);
            max_y = max_y.max(h);
        }
        Ok(Self {
            cols,
            rows,
            cell_size,
            heights,
            positive_z: false,
            min_y,
            max_y,
        })
    }

    /// Creates a height field with rows advancing toward positive Z, using the
    /// same row order and cell diagonals as the drawn height field.
    ///
    /// Returns `InvalidGrid` if the grid is invalid or a horizontal extent
    /// exceeds the range of `Fx`.
    pub fn new_positive_z(
        cols: usize,
        rows: usize,
        cell_size: Fx,
        heights: Vec<Fx>,
    ) -> Result<Self, Geom3dError> {
        let mut grid = Self::new(cols, rows, cell_size, heights)?;
        let last = (cols.max(rows) - 1) as i128 * i128::from(cell_size.0);
        if last > i128::from(i32::MAX) {
            return Err(Geom3dError::InvalidGrid);
        }
        grid.positive_z = true;
        Ok(grid)
    }

    /// Whether the grid's rows advance toward positive Z.
    pub fn is_positive_z(&self) -> bool {
        self.positive_z
    }

    pub fn bounds(&self) -> Aabb3 {
        let (max_x, min_z, max_z) = if self.positive_z {
            let last = self.pt(self.cols - 1, self.rows - 1);
            (last.x, Fx::ZERO, last.z)
        } else {
            let cs = self.cell_size;
            let max_x = cs.mul_sat(Fx::from_int((self.cols - 1) as i32));
            let min_z = cs.mul_sat(Fx::from_int((self.rows - 1) as i32)).neg();
            (max_x, min_z, Fx::ZERO)
        };
        Aabb3 {
            min: Vec3Fx::new(Fx::ZERO, self.min_y, min_z),
            max: Vec3Fx::new(max_x, self.max_y, max_z),
        }
    }

    pub fn cols(&self) -> usize {
        self.cols
    }

    pub fn rows(&self) -> usize {
        self.rows
    }

    pub fn cell_size(&self) -> Fx {
        self.cell_size
    }

    pub fn heights(&self) -> &[Fx] {
        &self.heights
    }

    fn row_axis(&self, z: i128) -> i128 {
        if self.positive_z { z } else { -z }
    }

    fn pt(&self, ix: usize, iz: usize) -> Vec3Fx {
        let cs = i128::from(self.cell_size.0);
        let lo = i128::from(i32::MIN);
        let hi = i128::from(i32::MAX);
        Vec3Fx::new(
            Fx((ix as i128 * cs).clamp(lo, hi) as i32),
            self.heights[iz * self.cols + ix],
            Fx(self.row_axis(iz as i128 * cs).clamp(lo, hi) as i32),
        )
    }

    fn cell_triangles(
        &self,
        cx: usize,
        cz: usize,
        point: impl Fn(usize, usize) -> Vec3Fx,
    ) -> [([Vec3Fx; 3], [bool; 3]); 2] {
        let (p00, p10, p01, p11) = (
            point(cx, cz),
            point(cx + 1, cz),
            point(cx, cz + 1),
            point(cx + 1, cz + 1),
        );
        let (near, far, left, right) = (cz > 0, cz + 2 < self.rows, cx > 0, cx + 2 < self.cols);
        if self.positive_z {
            [
                ([p00, p01, p11], [left, far, true]),
                ([p00, p11, p10], [true, right, near]),
            ]
        } else {
            [
                ([p00, p10, p11], [near, right, true]),
                ([p00, p11, p01], [true, far, left]),
            ]
        }
    }

    fn cell_tris(&self, cx: usize, cz: usize) -> [([Vec3Fx; 3], Vec3Fx, [bool; 3]); 2] {
        self.cell_triangles(cx, cz, |x, z| self.pt(x, z))
            .map(|(tri, shared)| {
                let cr = cross(sub(raw(tri[1]), raw(tri[0])), sub(raw(tri[2]), raw(tri[0])));
                (tri, norm_q30(cr).map_or(Vec3Fx::Y, vec3_q30), shared)
            })
    }

    pub fn raycast(&self, ray: Ray3) -> Option<RayHit3> {
        let box_hit = ray.intersect_aabb(self.bounds())?;
        let cs = i128::from(self.cell_size.0);
        let mut dir = ray.dir_q30.map(i128::from);
        let mut orig = raw(ray.origin);
        let toi = i128::from(box_hit.toi.0);
        let px = orig[0] + ((dir[0] * toi) >> 30);
        let pz = self.row_axis(orig[2] + ((dir[2] * toi) >> 30));
        dir[2] = self.row_axis(dir[2]);
        orig[2] = self.row_axis(orig[2]);
        let (mx, mz) = (self.cols as isize - 2, self.rows as isize - 2);
        let mut cx = (px.max(0) / cs).min(mx as i128) as isize;
        let mut cz = (pz.max(0) / cs).min(mz as i128) as isize;
        let (sx, sz) = (dir[0].signum() as isize, dir[2].signum() as isize);
        let step = |d: i128, c: isize, o: i128, pos_step: bool| -> (i128, i128) {
            if d == 0 {
                return (i128::MAX, i128::MAX);
            }
            let b = (c as i128 + i128::from(pos_step)) * cs;
            ((((b - o) << 30) / d).max(0), (cs << 30) / d.abs())
        };
        let (mut tx, dx) = step(dir[0], cx, orig[0], dir[0] > 0);
        let (mut tz, dz) = step(dir[2], cz, orig[2], dir[2] > 0);
        let mut best: Option<RayHit3> = None;
        for _ in 0..(self.cols + self.rows + 2) {
            for (pts, nrm, _) in self.cell_tris(cx as usize, cz as usize) {
                if let Some(h) = ray_triangle(ray, pts, nrm)
                    && best.is_none_or(|b| h.toi < b.toi)
                {
                    best = Some(h);
                }
            }
            let next_t = tx.min(tz);
            if next_t > i128::from(ray.max_dist.0)
                || best.is_some_and(|b| i128::from(b.toi.0) <= next_t)
            {
                break;
            }
            if tx <= tz {
                cx += sx;
                tx += dx;
            } else {
                cz += sz;
                tz += dz;
            }
            if cx < 0 || cx > mx || cz < 0 || cz > mz {
                break;
            }
        }
        best
    }

    pub fn contacts_convex(
        &self,
        shape: &Convex3,
        pos: Vec3Fx,
        rot: QuatFx,
        out: &mut Vec<Contact3>,
    ) {
        let q = shape
            .local_aabb()
            .transformed_bounds(Affine3::from_trs(pos, rot, Vec3Fx::ONE));
        let Some((xs, zs)) = self.overlapping_cells(q) else {
            return;
        };
        for cz in zs {
            for cx in xs.clone() {
                for (pts, nrm, sh) in self.cell_tris(cx, cz) {
                    if let Some(c) = convex_vs_triangle(shape, pos, rot, pts, nrm, sh) {
                        out.push(c);
                    }
                }
            }
        }
    }

    fn overlapping_cells(
        &self,
        bounds: Aabb3,
    ) -> Option<(RangeInclusive<usize>, RangeInclusive<usize>)> {
        if !bounds.overlaps(self.bounds()) {
            return None;
        }
        let cs = i128::from(self.cell_size.0);
        let index = |v: i128, max: usize| ((v.max(0) / cs) as usize).min(max);
        let (mx, mz) = (self.cols - 2, self.rows - 2);
        let z_min = self.row_axis(i128::from(bounds.min.z.0));
        let z_max = self.row_axis(i128::from(bounds.max.z.0));
        Some((
            index(i128::from(bounds.min.x.0), mx)..=index(i128::from(bounds.max.x.0), mx),
            index(z_min.min(z_max), mz)..=index(z_min.max(z_max), mz),
        ))
    }

    /// Visits triangles in cells overlapping a swept local AABB, with flags
    /// indicating which edges are shared with another terrain triangle.
    pub fn visit_cast_triangles(
        &self,
        swept: Aabb3,
        mut visit: impl FnMut([Vec3Fx; 3], [bool; 3]),
    ) {
        let Some((xs, zs)) = self.overlapping_cells(swept) else {
            return;
        };
        let point = |x: usize, z: usize| {
            if self.positive_z {
                self.pt(x, z)
            } else {
                // Keep the legacy cast's fixed-point conversion.
                Vec3Fx::new(
                    self.cell_size.mul_sat(Fx::from_int(x as i32)),
                    self.heights[z * self.cols + x],
                    self.cell_size.mul_sat(Fx::from_int(-(z as i32))),
                )
            }
        };
        for cz in zs {
            for cx in xs.clone() {
                for (pts, shared) in self.cell_triangles(cx, cz, point) {
                    visit(pts, shared);
                }
            }
        }
    }
}
