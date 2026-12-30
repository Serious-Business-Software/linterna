//! Two-bone IK that keeps the limits of the bones it turns (joint limits and springs contract, JSP-7).

use crate::anim::Pose3dEval;
use crate::data::{Bone3dId, SkeletonData3d};
use crate::ik::TwoBoneIk3d;
use crate::limits::{JointLimits3d, nearest, twist};
use crate::q30::{self, Dir};
use fixed::{Angle, Fx, QuatFx, Vec3Fx, isqrt_u64, isqrt_u128};

/// The lower bone's end as seen from the upper bone while the lower one folds about its hinge.
struct Fold {
    /// The turn from the upper bone to the lower one at rest, the hinge as the lower bone has it and as the upper one does.
    base: QuatFx,
    axis: Dir,
    hinge: Dir,
    range: [i64; 2],
    /// From the upper bone to the joint between, as the upper bone has it, and from there to the end, as the lower one does.
    joint: Vec3Fx,
    end: Vec3Fx,
}

fn sine(angle: i64) -> i64 {
    i64::from(Angle(angle as u32).sin().0)
}

impl Fold {
    /// `v` times the end folded by an angle is `[0] + [1] * cos + [2] * sin` of it, with 32 digits.
    fn along(&self, v: Vec3Fx) -> [i128; 3] {
        let hinge = q30::as_vec(self.hinge);
        let out = self.base.rotate(self.end);
        let on_hinge = (v.dot_wide(hinge) >> 30) * (out.dot_wide(hinge) >> 30);
        let [x, y, z] = [out.x.0, out.y.0, out.z.0].map(i128::from);
        let [a, b, c] = self.hinge.map(i128::from);
        let side = [b * z - c * y, c * x - a * z, a * y - b * x];
        let by_side = [v.x.0, v.y.0, v.z.0];
        let across = (0..3)
            .map(|i| i128::from(by_side[i]) * side[i])
            .sum::<i128>()
            >> 30;
        [on_hinge, v.dot_wide(out) - on_hinge, across]
    }

    /// The angle within the range at which the end is as far from the upper bone as `far`, or as near to that as it gets.
    /// Of two that are equally good, the one nearer to `now`.
    fn to_reach(&self, far: Fx, now: i64) -> i64 {
        let [flat, cos, sin] = self.along(self.joint);
        let sq = |v: Vec3Fx| v.length_sq_raw() as i128;
        let far = i128::from(far.0) * i128::from(far.0);
        let wanted = (far - sq(self.joint) - sq(self.end)) / 2 - flat;
        let Some((middle, size)) = polar(cos, sin) else {
            return nearest(now, self.range);
        };
        let one = i128::from(q30::ONE);
        let share = ((wanted << 30) / size).clamp(-one, one) as i64;
        let rest = isqrt_u64((q30::ONE * q30::ONE - share * share) as u64);
        let aside = i64::from(Angle::atan2(Fx(rest as i32), Fx(share as i32)).0);
        let [a, b] = [middle + aside, middle - aside].map(|t| nearest(signed(t), self.range));
        let off = |t: i64| (sine(t - middle + (1 << 30)) - (share >> 14)).abs();
        let turned = |t: i64| signed(t - now).abs();
        // An error of a thousandth is the rounding of the two sines.
        let (worse, better) = (off(a) > off(b) + 64, off(b) > off(a) + 64);
        if worse || (!better && turned(b) < turned(a)) {
            b
        } else {
            a
        }
    }

    /// The angle within the range at which the end is nearest to `target`, which is as the upper bone has it.
    fn to_touch(&self, target: Vec3Fx, now: i64) -> i64 {
        let [_, cos, sin] = self.along(target.sub_sat(self.joint));
        nearest(polar(cos, sin).map_or(now, |(best, _)| best), self.range)
    }
}

/// The angle and the length of `(x, y)`.
fn polar(x: i128, y: i128) -> Option<(i64, i128)> {
    let peak = x.unsigned_abs().max(y.unsigned_abs());
    if peak == 0 {
        return None;
    }
    let extra = (98 - peak.leading_zeros() as i32).max(0);
    let [a, b] = [x, y].map(|v| Fx((v >> extra) as i32));
    let shift = (66 - peak.leading_zeros() as i32).max(0);
    let sq = |v: i128| (v >> shift).unsigned_abs().pow(2);
    let size = i128::from(isqrt_u128(sq(x) + sq(y))) << shift;
    Some((i64::from(Angle::atan2(b, a).0 as i32), size.max(1)))
}

fn signed(angle: i64) -> i64 {
    i64::from(angle as i32)
}

impl Pose3dEval {
    /// [`Self::apply_two_bone_ik`] for bones that have limits. The end gets as near to the target as they allow, and both
    /// bones are within their limits after it. Without a limit on either it is the same as without `limits`.
    pub fn apply_two_bone_ik_within(
        &mut self,
        rig: &SkeletonData3d,
        ik: &TwoBoneIk3d,
        limits: &JointLimits3d,
    ) {
        let (u, l) = (usize::from(ik.upper.0), usize::from(ik.lower.0));
        let weight = Fx(ik.weight.0.clamp(0, Fx::ONE.0));
        let count = self.local.len().min(rig.bones().len());
        let known = [u, l, usize::from(ik.effector.0)]
            .iter()
            .all(|&b| b < count);
        let free = limits.get(ik.upper).is_none() && limits.get(ik.lower).is_none();
        if free || !known || u == l || weight == Fx::ZERO {
            return self.apply_two_bone_ik(rig, ik);
        }
        let before = [self.local[u].rot, self.local[l].rot];
        if let Some(fold) = self.fold(rig, ik, limits) {
            self.fold_to(rig, ik, &fold);
        } else {
            let whole = TwoBoneIk3d {
                weight: Fx::ONE,
                ..*ik
            };
            self.apply_two_bone_ik(rig, &whole);
        }
        let aimed = self.local[u].rot;
        limits.clamp_bone(rig, self, ik.upper);
        if self.local[u].rot != aimed {
            self.touch(rig, ik, limits);
        }
        limits.clamp_bone(rig, self, ik.lower);
        for (bone, was) in [(ik.upper, before[0]), (ik.lower, before[1])] {
            let at = &mut self.local[usize::from(bone.0)].rot;
            *at = was.slerp(*at, weight);
            limits.clamp_bone(rig, self, bone);
        }
    }

    fn parent_rot(&self, rig: &SkeletonData3d, bone: Bone3dId) -> QuatFx {
        let parent = rig.bones()[usize::from(bone.0)].parent;
        parent.map_or(QuatFx::IDENTITY, |p| self.world_rot(p))
    }

    fn fold(&self, rig: &SkeletonData3d, ik: &TwoBoneIk3d, limits: &JointLimits3d) -> Option<Fold> {
        let (axis, range) = limits.get(ik.lower)?.as_hinge()?;
        let (upper, upper_rot) = self.world_trs(ik.upper);
        let (lower, lower_rot) = self.world_trs(ik.lower);
        let end = self.world_pos(ik.effector).sub_sat(lower.translation);
        let to_upper = upper_rot.conjugate();
        let rest = rig.bones()[usize::from(ik.lower.0)].rest_rot;
        let base = to_upper.mul(self.parent_rot(rig, ik.lower)).mul(rest);
        Some(Fold {
            base,
            axis,
            hinge: q30::rotate(base, axis),
            range,
            joint: to_upper.rotate(lower.translation.sub_sat(upper.translation)),
            end: lower_rot.conjugate().rotate(end),
        })
    }

    fn fold_by(&mut self, rig: &SkeletonData3d, lower: Bone3dId, fold: &Fold, angle: i64) {
        let i = usize::from(lower.0);
        self.local[i].rot = rig.bones()[i].rest_rot.mul(q30::about(fold.axis, angle));
    }

    /// Folds the lower bone until the end is as far away as the target, points the upper one there, and rolls it until the
    /// joint between is on the side of the pole.
    fn fold_to(&mut self, rig: &SkeletonData3d, ik: &TwoBoneIk3d, fold: &Fold) {
        let (upper, upper_rot) = self.world_trs(ik.upper);
        let to_target = ik.target_local.sub_sat(upper.translation);
        let now = self.folded(rig, ik.lower, fold);
        let angle = fold.to_reach(to_target.length(), now);
        self.fold_by(rig, ik.lower, fold, angle);
        let end = self.world_pos(ik.effector).sub_sat(upper.translation);
        let (Some(end), Some(aim)) = (q30::of(end), q30::of(to_target)) else {
            return;
        };
        let mut turned = q30::turn_between(end, aim).mul(upper_rot);
        // How far the pole and the joint are from the line to the target.
        let beside = |v: Vec3Fx| {
            let aim = q30::as_vec(aim);
            let along = v.dot_wide(aim) >> 30;
            let off = [(v.x, aim.x), (v.y, aim.y), (v.z, aim.z)]
                .map(|(v, a)| i64::from(v.0) - ((along * i128::from(a.0)) >> 30) as i64);
            // Less than a few units of an `Fx` is no side at all.
            q30::unit(off).filter(|_| off.iter().any(|c| c.abs() > 4))
        };
        let joint = beside(turned.rotate(fold.joint));
        let pole = beside(ik.pole_local.sub_sat(upper.translation));
        if let (Some(joint), Some(pole)) = (joint, pole) {
            let roll = i64::from(q30::angle(joint, pole).0);
            let back = q30::cross(joint, pole)
                .iter()
                .zip(aim)
                .map(|(&c, a)| i128::from(c) * i128::from(a))
                .sum::<i128>()
                < 0;
            turned = q30::about(aim, if back { -roll } else { roll }).mul(turned);
        }
        self.local[usize::from(ik.upper.0)].rot =
            self.parent_rot(rig, ik.upper).conjugate().mul(turned);
    }

    /// How far the lower bone is folded now.
    fn folded(&self, rig: &SkeletonData3d, lower: Bone3dId, fold: &Fold) -> i64 {
        let i = usize::from(lower.0);
        let from_rest = rig.bones()[i].rest_rot.conjugate().mul(self.local[i].rot);
        twist(from_rest, fold.axis)
    }

    /// Turns the lower bone alone, to bring the end nearer to the target.
    fn touch(&mut self, rig: &SkeletonData3d, ik: &TwoBoneIk3d, limits: &JointLimits3d) {
        if let Some(fold) = self.fold(rig, ik, limits) {
            let (upper, upper_rot) = self.world_trs(ik.upper);
            let target = ik.target_local.sub_sat(upper.translation);
            let now = self.folded(rig, ik.lower, &fold);
            let angle = fold.to_touch(upper_rot.conjugate().rotate(target), now);
            return self.fold_by(rig, ik.lower, &fold, angle);
        }
        self.point(rig, ik.lower, ik);
    }

    /// Turns one bone the shortest way that points the end at the target.
    fn point(&mut self, rig: &SkeletonData3d, bone: Bone3dId, ik: &TwoBoneIk3d) {
        let (place, rot) = self.world_trs(bone);
        let from_here = |p: Vec3Fx| q30::of(p.sub_sat(place.translation));
        if let (Some(end), Some(aim)) = (
            from_here(self.world_pos(ik.effector)),
            from_here(ik.target_local),
        ) {
            let turned = q30::turn_between(end, aim).mul(rot);
            self.local[usize::from(bone.0)].rot =
                self.parent_rot(rig, bone).conjugate().mul(turned);
        }
    }
}
