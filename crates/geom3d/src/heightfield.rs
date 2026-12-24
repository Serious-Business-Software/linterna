use crate::gjk::{cross, norm_q30, raw, sub, vec3_q30};
use crate::shapes::{Contact3, Convex3};
use crate::tri::{Geom3dError, convex_vs_triangle, ray_triangle};
use fixed::{Aabb3, Affine3, Fx, QuatFx, Ray3, RayHit3, Vec3Fx};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeightField3 {
    cols: usize,
    rows: usize,
    cell_size: Fx,
    heights: Vec<Fx>,
    min_y: Fx,
    max_y: Fx,
}

impl HeightField3 {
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
            min_y,
            max_y,
        })
    }

    pub fn bounds(&self) -> Aabb3 {
        let cs = self.cell_size;
        let max_x = cs.mul_sat(Fx::from_int((self.cols - 1) as i32));
        let min_z = cs.mul_sat(Fx::from_int((self.rows - 1) as i32)).neg();
        Aabb3 {
            min: Vec3Fx::new(Fx::ZERO, self.min_y, min_z),
            max: Vec3Fx::new(max_x, self.max_y, Fx::ZERO),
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

    fn pt(&self, ix: usize, iz: usize) -> Vec3Fx {
        let cs = i128::from(self.cell_size.0);
        let lo = i128::from(i32::MIN);
        let hi = i128::from(i32::MAX);
        Vec3Fx::new(
            Fx((ix as i128 * cs).clamp(lo, hi) as i32),
            self.heights[iz * self.cols + ix],
            Fx((-(iz as i128 * cs)).clamp(lo, hi) as i32),
        )
    }

    fn cell_tris(&self, cx: usize, cz: usize) -> [([Vec3Fx; 3], Vec3Fx, [bool; 3]); 2] {
        let (p00, p10, p01, p11) = (
            self.pt(cx, cz),
            self.pt(cx + 1, cz),
            self.pt(cx, cz + 1),
            self.pt(cx + 1, cz + 1),
        );
        let nrm = |tri: [Vec3Fx; 3]| {
            let cr = cross(sub(raw(tri[1]), raw(tri[0])), sub(raw(tri[2]), raw(tri[0])));
            norm_q30(cr).map_or(Vec3Fx::Y, vec3_q30)
        };
        let t0 = [p00, p10, p11];
        let t1 = [p00, p11, p01];
        let s0 = [cz > 0, cx + 2 < self.cols, true];
        let s1 = [true, cz + 2 < self.rows, cx > 0];
        [(t0, nrm(t0), s0), (t1, nrm(t1), s1)]
    }

    pub fn raycast(&self, ray: Ray3) -> Option<RayHit3> {
        let box_hit = ray.intersect_aabb(self.bounds())?;
        let cs = i128::from(self.cell_size.0);
        let dir = ray.dir_q30.map(i128::from);
        let orig = raw(ray.origin);
        let px = orig[0] + ((dir[0] * i128::from(box_hit.toi.0)) >> 30);
        let pnz = -(orig[2] + ((dir[2] * i128::from(box_hit.toi.0)) >> 30));
        let (mx, mz) = (self.cols as isize - 2, self.rows as isize - 2);
        let mut cx = (px.max(0) / cs).min(mx as i128) as isize;
        let mut cz = (pnz.max(0) / cs).min(mz as i128) as isize;
        let (sx, sz) = (dir[0].signum() as isize, -(dir[2].signum() as isize));
        let step = |d: i128, c: isize, o: i128, pos_step: bool| -> (i128, i128) {
            if d == 0 {
                return (i128::MAX, i128::MAX);
            }
            let b = (c as i128 + i128::from(pos_step)) * cs;
            ((((b - o) << 30) / d).max(0), (cs << 30) / d.abs())
        };
        let (mut tx, dx) = step(dir[0], cx, orig[0], dir[0] > 0);
        let (mut tz, dz) = step(-dir[2], cz, -orig[2], dir[2] < 0);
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
        if !q.overlaps(self.bounds()) {
            return;
        }
        let cs = i128::from(self.cell_size.0);
        let (mx, mz) = (self.cols - 2, self.rows - 2);
        let cx0 = ((i128::from(q.min.x.0).max(0) / cs) as usize).min(mx);
        let cx1 = ((i128::from(q.max.x.0).max(0) / cs) as usize).min(mx);
        let cz0 = (((-i128::from(q.max.z.0)).max(0) / cs) as usize).min(mz);
        let cz1 = (((-i128::from(q.min.z.0)).max(0) / cs) as usize).min(mz);
        for cz in cz0..=cz1 {
            for cx in cx0..=cx1 {
                for (pts, nrm, sh) in self.cell_tris(cx, cz) {
                    if let Some(c) = convex_vs_triangle(shape, pos, rot, pts, nrm, sh) {
                        out.push(c);
                    }
                }
            }
        }
    }
}
