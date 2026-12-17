//! Bone transforms (rule 6): a `Local` as an `Affine`, the four inherit modes, and the setup pose's world
//! transforms. Every step saturates through a `Sat` (rule 7).

use crate::data::{Inherit, Local, SkeletonData};
use fixed::{Affine, Angle, Fx, Sat, Vec2Fx};

impl Local {
    /// Scale, then shear, then rotate, then translate (rule 6's local order).
    pub fn to_affine_c(&self, sat: &mut Sat) -> Affine {
        Affine::from_parts_c(
            Vec2Fx::new(self.x, self.y),
            Angle::from_degrees_fx(self.rotation),
            Vec2Fx::new(self.scale_x, self.scale_y),
            [
                Angle::from_degrees_fx(self.shear_x),
                Angle::from_degrees_fx(self.shear_y),
            ],
            sat,
        )
    }
}

/// The linear part of `m` (its translation set to 0).
fn linear(m: Affine) -> Affine {
    Affine {
        tx: Fx::ZERO,
        ty: Fx::ZERO,
        ..m
    }
}

/// A child's world transform from its parent's world transform and its own local transform (rule 6). The
/// translation is always `P*l + t`; the linear part depends on `inherit`.
pub fn compose(parent: Affine, local: Affine, inherit: Inherit, sat: &mut Sat) -> Affine {
    let t = parent.apply_c(Vec2Fx::new(local.tx, local.ty), sat);
    let l = linear(local);
    let m = match inherit {
        Inherit::Normal => linear(parent).then_c(l, sat),
        Inherit::OnlyTranslation => l,
        Inherit::NoRotation => keep_scale(parent, sat).then_c(l, sat),
        Inherit::NoScale => keep_rotation(parent, sat).then_c(l, sat),
    };
    Affine {
        tx: t.x,
        ty: t.y,
        ..m
    }
}

/// `D = [[sx, 0], [0, sy]]`: `sx` the length of the parent's first column, `sy = |det| / sx` (0 when `sx` is 0).
fn keep_scale(parent: Affine, sat: &mut Sat) -> Affine {
    let sx = sat.narrow(i64::from(Vec2Fx::new(parent.a, parent.c).length_raw()));
    let sy = if sx.raw() == 0 {
        Fx::ZERO
    } else {
        let det = i128::from(parent.det_raw().unsigned_abs());
        sat.narrow_wide(det / i128::from(sx.raw()))
    };
    Affine {
        a: sx,
        d: sy,
        ..Affine::IDENTITY
    }
}

/// The rotation by the angle of the parent's first column, times `[[1, 0], [0, -1]]` when its determinant is
/// negative.
fn keep_rotation(parent: Affine, sat: &mut Sat) -> Affine {
    let (sin, cos) = parent.rotation().sin_cos();
    let neg_sin = Fx::ZERO.sub_sat_c(sin, sat);
    let (b, d) = if parent.det_raw() < 0 {
        (sin, Fx::ZERO.sub_sat_c(cos, sat))
    } else {
        (neg_sin, cos)
    };
    Affine {
        a: cos,
        b,
        c: sin,
        d,
        tx: Fx::ZERO,
        ty: Fx::ZERO,
    }
}

impl SkeletonData {
    /// Every bone's world transform in the setup pose (unflipped), in bone order, and the saturations it took.
    pub fn setup_world(&self) -> (Vec<Affine>, Sat) {
        let mut sat = Sat::default();
        let locals: Vec<Local> = self.bones.iter().map(|b| b.setup).collect();
        (self.world(&locals, &mut sat), sat)
    }

    /// Every bone's world transform from its local transform, in bone order (rule 6). `locals` has one per bone.
    pub fn world(&self, locals: &[Local], sat: &mut Sat) -> Vec<Affine> {
        let mut world: Vec<Affine> = Vec::with_capacity(self.bones.len());
        for (bone, local) in self.bones.iter().zip(locals) {
            let parent = bone
                .parent
                .and_then(|p| world.get(usize::from(p)).copied())
                .unwrap_or(Affine::IDENTITY);
            let local = local.to_affine_c(sat);
            world.push(compose(parent, local, bone.inherit, sat));
        }
        world
    }
}
