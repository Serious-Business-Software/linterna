//! IK (rule 17): one bone turns its x axis toward the target; two bones solve the law of cosines so the child's tip
//! reaches it, or point at it when out of reach. Everything is solved in the space of the first bone's parent (the
//! grandparent of the chain), so a reflected ancestor mirrors the bend rather than flipping it, and only rotations
//! change, blended from the animated ones by the constraint's mix along the shorter arc.

use crate::blend::mix_rotation;
use crate::data::{Local, SkeletonData};
use crate::timeline::IkPose;
use fixed::{Affine, Angle, Fx, Sat, Vec2Fx};

fn sub(a: Vec2Fx, b: Vec2Fx, sat: &mut Sat) -> Vec2Fx {
    Vec2Fx::new(a.x.sub_sat_c(b.x, sat), a.y.sub_sat_c(b.y, sat))
}

fn origin(m: Affine) -> Vec2Fx {
    Vec2Fx::new(m.tx, m.ty)
}

fn heading(v: Vec2Fx) -> Angle {
    Angle::atan2(v.y, v.x)
}

/// The turn from `from` to `to` the short way, in degrees as a raw `Fx`.
fn turn(from: Angle, to: Angle) -> Fx {
    Angle(to.0.wrapping_sub(from.0)).to_degrees_fx()
}

/// The parent's angle off the line to the target, from the law of cosines on the three lengths (raw units); 0 when
/// the target is out of reach.
fn elbow(l1: i128, l2: i128, d: i128) -> Angle {
    if d >= l1 + l2 {
        return Angle::ZERO;
    }
    let num = (l1 * l1 + d * d - l2 * l2) * 65536;
    let cos = (num / (2 * l1 * d)).clamp(-65536, 65536);
    Fx(cos as i32).acos_angle()
}

impl SkeletonData {
    /// Solves IK constraint `i` toward `target` (unflipped skeleton space) and writes its bones' local rotations in
    /// `locals`, where `world` holds every bone's current unflipped world transform. A degenerate case (no inverse
    /// for the grandparent, the target at the first bone's origin, a zero-length first bone) keeps the animated pose.
    pub fn solve_ik(
        &self,
        i: usize,
        pose: IkPose,
        target: Vec2Fx,
        world: &[Affine],
        locals: &mut [Local],
        sat: &mut Sat,
    ) {
        let Some(ik) = self.ik.get(i) else {
            return;
        };
        let Some(&first) = ik.bones.first() else {
            return;
        };
        let parent = usize::from(first);
        let (Some(bone), Some(&w)) = (self.bones.get(parent), world.get(parent)) else {
            return;
        };
        let grand = match bone.parent {
            Some(g) => *world.get(usize::from(g)).unwrap_or(&Affine::IDENTITY),
            None => Affine::IDENTITY,
        };
        let Some(inv) = grand.inverse_c(sat) else {
            return;
        };
        let t = inv.apply_c(target, sat);
        let p = inv.then_c(w, sat);
        let to_target = sub(t, origin(p), sat);
        if to_target == Vec2Fx::ZERO {
            return;
        }
        let aim = heading(to_target);
        let (dp, child) = match ik.bones.get(1).map(|c| usize::from(*c)) {
            None => (turn(p.rotation(), aim), None),
            Some(c) => {
                let (Some(cb), Some(&cw), Some(pin)) =
                    (self.bones.get(c), world.get(c), p.inverse_c(sat))
                else {
                    return;
                };
                let m = inv.then_c(cw, sat);
                let tip = m.apply_c(Vec2Fx::new(cb.length, Fx::ZERO), sat);
                let (v1, v2) = (sub(origin(m), origin(p), sat), sub(tip, origin(m), sat));
                let l1 = i128::from(v1.length_raw());
                if l1 == 0 {
                    return;
                }
                let d = i128::from(to_target.length_raw());
                let a = elbow(l1, i128::from(v2.length_raw()), d).0;
                let a1 = Angle(if pose.bend_positive {
                    aim.0.wrapping_sub(a)
                } else {
                    aim.0.wrapping_add(a)
                });
                let (sin, cos) = a1.sin_cos();
                let kx = sat.narrow_wide((l1 * i128::from(cos.raw())) >> 16);
                let ky = sat.narrow_wide((l1 * i128::from(sin.raw())) >> 16);
                let knee = Vec2Fx::new(p.tx.add_sat_c(kx, sat), p.ty.add_sat_c(ky, sat));
                let rest = sub(t, knee, sat);
                let a2 = if rest == Vec2Fx::ZERO {
                    a1
                } else {
                    heading(rest)
                };
                let spin = Angle(a1.0.wrapping_sub(heading(v1).0));
                // The child's turn is found in its parent's frame (the parent turned by `spin`), so a reflected or
                // unevenly scaled parent still brings the tip to the target: the wanted direction and the child's
                // x axis, both mapped back through the parent's linear part.
                let (s, co) = Angle(a2.0.wrapping_sub(spin.0)).sin_cos();
                let want = heading(pin.apply_vector_c(Vec2Fx::new(co, s), sat));
                let now = heading(pin.apply_vector_c(Vec2Fx::new(m.a, m.c), sat));
                (turn(heading(v1), a1), Some((c, turn(now, want))))
            }
        };
        for (bone, delta) in [(parent, dp)].into_iter().chain(child) {
            if let Some(local) = locals.get_mut(bone) {
                let r = local.rotation;
                local.rotation = mix_rotation(r, r.add_sat_c(delta, sat), pose.mix, sat);
            }
        }
    }
}
