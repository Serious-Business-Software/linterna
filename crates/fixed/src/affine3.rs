//! A 3D affine transform in `Fx`, saturating instead of wrapping (`Sat`).

use crate::fx::Fx;
use crate::quat::QuatFx;
use crate::sat::{Sat, floor_div};
use crate::vec3::Vec3Fx;

/// 3D affine transform: `cols` holds the images of the `+X`, `+Y`, `+Z` axes and `translation`
/// holds the origin shift. Every operation computes in `i128` and saturates to `Fx` (`*_c` counts clamps).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Affine3 {
    pub cols: [Vec3Fx; 3],
    pub translation: Vec3Fx,
}

impl Default for Affine3 {
    fn default() -> Self {
        Self::IDENTITY
    }
}

fn dot3_shifted(a: Fx, b: Fx, c: Fx, v: Vec3Fx) -> i128 {
    (i128::from(a.0) * i128::from(v.x.0)
        + i128::from(b.0) * i128::from(v.y.0)
        + i128::from(c.0) * i128::from(v.z.0))
        >> 16
}

fn cross_raw(a: Vec3Fx, b: Vec3Fx) -> [i128; 3] {
    let [ax, ay, az] = [a.x.0, a.y.0, a.z.0].map(i128::from);
    let [bx, by, bz] = [b.x.0, b.y.0, b.z.0].map(i128::from);
    [ay * bz - az * by, az * bx - ax * bz, ax * by - ay * bx]
}

fn rotate_axis_c(q: QuatFx, v: Vec3Fx, sat: &mut Sat) -> Vec3Fx {
    let [qx, qy, qz, qw] = q.components_q30().map(i128::from);
    let [vx, vy, vz] = [v.x.0, v.y.0, v.z.0].map(i128::from);
    let (tx, ty, tz) = (
        2 * (qy * vz - qz * vy),
        2 * (qz * vx - qx * vz),
        2 * (qx * vy - qy * vx),
    );
    let (cx, cy, cz) = (qy * tz - qz * ty, qz * tx - qx * tz, qx * ty - qy * tx);
    let finish = |raw: i128, s: &mut Sat| {
        let half = 1i128 << 59;
        let q = if raw >= 0 {
            (raw + half) >> 60
        } else {
            -((-raw + half) >> 60)
        };
        s.narrow_wide(q)
    };
    Vec3Fx::new(
        finish((vx << 60) + qw * tx + cx, sat),
        finish((vy << 60) + qw * ty + cy, sat),
        finish((vz << 60) + qw * tz + cz, sat),
    )
}

impl Affine3 {
    pub const IDENTITY: Affine3 = Affine3 {
        cols: [Vec3Fx::X, Vec3Fx::Y, Vec3Fx::Z],
        translation: Vec3Fx::ZERO,
    };

    pub fn from_trs(translate: Vec3Fx, rotation: QuatFx, scale: Vec3Fx) -> Affine3 {
        Self::from_trs_c(translate, rotation, scale, &mut Sat::default())
    }

    pub fn from_trs_c(
        translate: Vec3Fx,
        rotation: QuatFx,
        scale: Vec3Fx,
        sat: &mut Sat,
    ) -> Affine3 {
        Affine3 {
            cols: [
                rotate_axis_c(rotation, Vec3Fx::new(scale.x, Fx::ZERO, Fx::ZERO), sat),
                rotate_axis_c(rotation, Vec3Fx::new(Fx::ZERO, scale.y, Fx::ZERO), sat),
                rotate_axis_c(rotation, Vec3Fx::new(Fx::ZERO, Fx::ZERO, scale.z), sat),
            ],
            translation: translate,
        }
    }

    /// `self` applied after `child`: `parent.then(local)` is the child's world transform.
    pub fn then(self, child: Affine3) -> Affine3 {
        self.then_c(child, &mut Sat::default())
    }

    /// [`Affine3::then`], counting clamps in `sat`.
    pub fn then_c(self, child: Affine3, sat: &mut Sat) -> Affine3 {
        let translation = self.apply_c(child.translation, sat);
        Affine3 {
            cols: [
                self.apply_vector_c(child.cols[0], sat),
                self.apply_vector_c(child.cols[1], sat),
                self.apply_vector_c(child.cols[2], sat),
            ],
            translation,
        }
    }

    /// The image of point `p`.
    pub fn apply(self, p: Vec3Fx) -> Vec3Fx {
        self.apply_c(p, &mut Sat::default())
    }

    /// [`Affine3::apply`], counting clamps in `sat`.
    pub fn apply_c(self, p: Vec3Fx, sat: &mut Sat) -> Vec3Fx {
        let [c0, c1, c2] = self.cols;
        let x = dot3_shifted(c0.x, c1.x, c2.x, p) + i128::from(self.translation.x.0);
        let y = dot3_shifted(c0.y, c1.y, c2.y, p) + i128::from(self.translation.y.0);
        let z = dot3_shifted(c0.z, c1.z, c2.z, p) + i128::from(self.translation.z.0);
        Vec3Fx::new(sat.narrow_wide(x), sat.narrow_wide(y), sat.narrow_wide(z))
    }

    /// The image of vector `v` (ignoring translation).
    pub fn apply_vector(self, v: Vec3Fx) -> Vec3Fx {
        self.apply_vector_c(v, &mut Sat::default())
    }

    /// [`Affine3::apply_vector`], counting clamps in `sat`.
    pub fn apply_vector_c(self, v: Vec3Fx, sat: &mut Sat) -> Vec3Fx {
        let [c0, c1, c2] = self.cols;
        Vec3Fx::new(
            sat.narrow_wide(dot3_shifted(c0.x, c1.x, c2.x, v)),
            sat.narrow_wide(dot3_shifted(c0.y, c1.y, c2.y, v)),
            sat.narrow_wide(dot3_shifted(c0.z, c1.z, c2.z, v)),
        )
    }

    /// Exact Q48.48 determinant `col0 . (col1 x col2)`.
    pub fn det_raw(self) -> i128 {
        let [c0, c1, c2] = self.cols;
        let k = cross_raw(c1, c2);
        i128::from(c0.x.0) * k[0] + i128::from(c0.y.0) * k[1] + i128::from(c0.z.0) * k[2]
    }

    /// Inverse transform, or `None` when the determinant is 0.
    pub fn inverse(self) -> Option<Affine3> {
        self.inverse_c(&mut Sat::default())
    }

    /// [`Affine3::inverse`], counting clamps in `sat`.
    pub fn inverse_c(self, sat: &mut Sat) -> Option<Affine3> {
        let [c0, c1, c2] = self.cols;
        let r0 = cross_raw(c1, c2);
        let det =
            i128::from(c0.x.0) * r0[0] + i128::from(c0.y.0) * r0[1] + i128::from(c0.z.0) * r0[2];
        if det == 0 {
            return None;
        }
        let r1 = cross_raw(c2, c0);
        let r2 = cross_raw(c0, c1);
        let mut inv = |adj: i128| sat.narrow_wide(floor_div(adj << 32, det));
        let cols = [
            Vec3Fx::new(inv(r0[0]), inv(r1[0]), inv(r2[0])),
            Vec3Fx::new(inv(r0[1]), inv(r1[1]), inv(r2[1])),
            Vec3Fx::new(inv(r0[2]), inv(r1[2]), inv(r2[2])),
        ];
        let t = self.translation;
        let translation = Vec3Fx::new(
            sat.narrow_wide(-dot3_shifted(cols[0].x, cols[1].x, cols[2].x, t)),
            sat.narrow_wide(-dot3_shifted(cols[0].y, cols[1].y, cols[2].y, t)),
            sat.narrow_wide(-dot3_shifted(cols[0].z, cols[1].z, cols[2].z, t)),
        );
        Some(Affine3 { cols, translation })
    }
}
