//! A 2D affine transform in `Fx`, saturating instead of wrapping (skeletal animation contract, rule 7).

use crate::angle::Angle;
use crate::fx::Fx;
use crate::sat::{Sat, floor_div};
use crate::vec2::Vec2Fx;

/// `x' = a*x + b*y + tx`, `y' = c*x + d*y + ty`. `(a, c)` is the image of the x axis and `(b, d)` of the y axis.
/// Every method computes in `i64` (or `i128`) and saturates when it narrows to `Fx`; the `_c` forms count the
/// clamps in a [`Sat`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Affine {
    pub a: Fx,
    pub b: Fx,
    pub c: Fx,
    pub d: Fx,
    pub tx: Fx,
    pub ty: Fx,
}

fn prod(x: Fx, y: Fx) -> i64 {
    i64::from(x.0) * i64::from(y.0)
}

/// `(x1 * y1 + x2 * y2) >> 16` in `i128`: two products near 2^62 sum past `i64`.
fn dot(x1: Fx, y1: Fx, x2: Fx, y2: Fx) -> i128 {
    (i128::from(prod(x1, y1)) + i128::from(prod(x2, y2))) >> 16
}

impl Affine {
    pub const IDENTITY: Affine = Affine {
        a: Fx::ONE,
        b: Fx::ZERO,
        c: Fx::ZERO,
        d: Fx::ONE,
        tx: Fx::ZERO,
        ty: Fx::ZERO,
    };

    /// Scale by `scale`, then shear (the x axis turned by `shear[0]` and the y axis by `shear[1]`), then rotate by
    /// `rotation`, then translate by `translate`.
    pub fn from_parts(
        translate: Vec2Fx,
        rotation: Angle,
        scale: Vec2Fx,
        shear: [Angle; 2],
    ) -> Affine {
        Affine::from_parts_c(translate, rotation, scale, shear, &mut Sat::default())
    }

    /// [`Affine::from_parts`], counting clamps in `sat`.
    pub fn from_parts_c(
        translate: Vec2Fx,
        rotation: Angle,
        scale: Vec2Fx,
        shear: [Angle; 2],
        sat: &mut Sat,
    ) -> Affine {
        let (xs, xc) = rotation.wrapping_add(shear[0]).sin_cos();
        let (ys, yc) = rotation.wrapping_add(shear[1]).sin_cos();
        Affine {
            a: sat.narrow(prod(scale.x, xc) >> 16),
            b: sat.narrow(-prod(scale.y, ys) >> 16),
            c: sat.narrow(prod(scale.x, xs) >> 16),
            d: sat.narrow(prod(scale.y, yc) >> 16),
            tx: translate.x,
            ty: translate.y,
        }
    }

    /// `self` applied after `child`: `parent.then(local)` is the child's world transform.
    pub fn then(self, child: Affine) -> Affine {
        self.then_c(child, &mut Sat::default())
    }

    /// [`Affine::then`], counting clamps in `sat`.
    pub fn then_c(self, child: Affine, sat: &mut Sat) -> Affine {
        let t = self.apply_c(Vec2Fx::new(child.tx, child.ty), sat);
        Affine {
            a: sat.narrow_wide(dot(self.a, child.a, self.b, child.c)),
            b: sat.narrow_wide(dot(self.a, child.b, self.b, child.d)),
            c: sat.narrow_wide(dot(self.c, child.a, self.d, child.c)),
            d: sat.narrow_wide(dot(self.c, child.b, self.d, child.d)),
            tx: t.x,
            ty: t.y,
        }
    }

    /// The image of the point `p`.
    pub fn apply(self, p: Vec2Fx) -> Vec2Fx {
        self.apply_c(p, &mut Sat::default())
    }

    /// [`Affine::apply`], counting clamps in `sat`.
    pub fn apply_c(self, p: Vec2Fx, sat: &mut Sat) -> Vec2Fx {
        let x = dot(self.a, p.x, self.b, p.y) + i128::from(self.tx.0);
        let y = dot(self.c, p.x, self.d, p.y) + i128::from(self.ty.0);
        Vec2Fx::new(sat.narrow_wide(x), sat.narrow_wide(y))
    }

    /// The image of the vector `v` (no translation).
    pub fn apply_vector(self, v: Vec2Fx) -> Vec2Fx {
        self.apply_vector_c(v, &mut Sat::default())
    }

    /// [`Affine::apply_vector`], counting clamps in `sat`.
    pub fn apply_vector_c(self, v: Vec2Fx, sat: &mut Sat) -> Vec2Fx {
        let x = dot(self.a, v.x, self.b, v.y);
        let y = dot(self.c, v.x, self.d, v.y);
        Vec2Fx::new(sat.narrow_wide(x), sat.narrow_wide(y))
    }

    /// The determinant `a*d - b*c` in raw Q32.32 units.
    pub fn det_raw(self) -> i64 {
        prod(self.a, self.d) - prod(self.b, self.c)
    }

    /// The inverse transform, or `None` when the determinant is 0.
    pub fn inverse(self) -> Option<Affine> {
        self.inverse_c(&mut Sat::default())
    }

    /// [`Affine::inverse`], counting clamps in `sat`.
    pub fn inverse_c(self, sat: &mut Sat) -> Option<Affine> {
        let det = i128::from(self.det_raw());
        if det == 0 {
            return None;
        }
        // An entry `e / det` in Q16.16 is `e_raw * 2^32 / det_raw`.
        let inv = |e: i64, sat: &mut Sat| sat.narrow_wide(floor_div(i128::from(e) << 32, det));
        let a = inv(i64::from(self.d.0), sat);
        let b = inv(-i64::from(self.b.0), sat);
        let c = inv(-i64::from(self.c.0), sat);
        let d = inv(i64::from(self.a.0), sat);
        let tx = -dot(a, self.tx, b, self.ty);
        let ty = -dot(c, self.tx, d, self.ty);
        Some(Affine {
            a,
            b,
            c,
            d,
            tx: sat.narrow_wide(tx),
            ty: sat.narrow_wide(ty),
        })
    }
}
