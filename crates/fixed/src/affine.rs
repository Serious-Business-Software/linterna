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
            a: sat.narrow((prod(self.a, child.a) + prod(self.b, child.c)) >> 16),
            b: sat.narrow((prod(self.a, child.b) + prod(self.b, child.d)) >> 16),
            c: sat.narrow((prod(self.c, child.a) + prod(self.d, child.c)) >> 16),
            d: sat.narrow((prod(self.c, child.b) + prod(self.d, child.d)) >> 16),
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
        let x = ((prod(self.a, p.x) + prod(self.b, p.y)) >> 16) + i64::from(self.tx.0);
        let y = ((prod(self.c, p.x) + prod(self.d, p.y)) >> 16) + i64::from(self.ty.0);
        Vec2Fx::new(sat.narrow(x), sat.narrow(y))
    }

    /// The image of the vector `v` (no translation).
    pub fn apply_vector(self, v: Vec2Fx) -> Vec2Fx {
        self.apply_vector_c(v, &mut Sat::default())
    }

    /// [`Affine::apply_vector`], counting clamps in `sat`.
    pub fn apply_vector_c(self, v: Vec2Fx, sat: &mut Sat) -> Vec2Fx {
        let x = (prod(self.a, v.x) + prod(self.b, v.y)) >> 16;
        let y = (prod(self.c, v.x) + prod(self.d, v.y)) >> 16;
        Vec2Fx::new(sat.narrow(x), sat.narrow(y))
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
        let tx = -((prod(a, self.tx) + prod(b, self.ty)) >> 16);
        let ty = -((prod(c, self.tx) + prod(d, self.ty)) >> 16);
        Some(Affine {
            a,
            b,
            c,
            d,
            tx: sat.narrow(tx),
            ty: sat.narrow(ty),
        })
    }
}
