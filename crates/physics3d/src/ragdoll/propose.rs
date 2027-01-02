//! Proposing a [`RagdollDef`] from a [`SkeletonData3d`].

use super::{
    RAGDOLL_DEFAULT_FILTER, RagdollBodyDef, RagdollDef, RagdollError, RagdollJoint, RagdollShape,
};
use fixed::{Angle, Fx, QuatFx, Vec3Fx};
use skel3d::{Bone3dId, BoneData3d, JointLimit3d, JointLimits3d, SkeletonData3d};

/// Proposes a validated [`RagdollDef`] from a skeleton's rest geometry.
pub fn propose_ragdoll(rig: &SkeletonData3d) -> Result<RagdollDef, RagdollError> {
    propose_ragdoll_with(rig, None)
}

/// Proposes a validated [`RagdollDef`] from a skeleton's rest geometry and optional joint limits.
///
/// Hinge limits are kept directly; cone and oval limits become limited hinges about a perpendicular
/// bend axis because `physics3d` ball joints have no swing limits yet.
pub fn propose_ragdoll_with(
    rig: &SkeletonData3d,
    limits: Option<&JointLimits3d>,
) -> Result<RagdollDef, RagdollError> {
    let bones = rig.bones();
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); bones.len()];
    for (i, b) in bones.iter().enumerate() {
        if let Some(p) = b.parent {
            children[usize::from(p.0)].push(i);
        }
    }
    let min_span = Fx::ratio(1, 20);
    let mut bodies = Vec::new();
    for (i, b) in bones.iter().enumerate() {
        let id = Bone3dId(i as u16);
        let span = bone_span(bones, &children[i]);
        let len = span.length();
        let is_root = b.parent.is_none();
        if !is_root && children[i].is_empty() && b.rest_pos.length() < min_span {
            continue;
        }
        let (shape, local_offset, local_rot, mass) = if len < min_span {
            let r = b
                .rest_pos
                .length()
                .mul_sat(Fx::ratio(3, 10))
                .clamp(Fx::ratio(3, 50), Fx::ratio(1, 5));
            let offset = if b.rest_pos == Vec3Fx::ZERO {
                Vec3Fx::ZERO
            } else {
                b.rest_pos.normalize_or_zero().scale_sat(r)
            };
            let m = if is_root {
                Fx::from_int(6)
            } else {
                Fx::from_int(2)
            };
            (
                RagdollShape::Sphere { radius: r },
                offset,
                QuatFx::IDENTITY,
                m,
            )
        } else {
            let radius = len
                .mul_sat(Fx::ratio(22, 100))
                .clamp(Fx::ratio(1, 20), Fx::ratio(11, 50));
            let half_height = len
                .mul_sat(Fx::ratio(42, 100))
                .sub_sat(radius)
                .max(Fx::ratio(1, 50));
            let base = len
                .mul_sat(Fx::from_int(10))
                .clamp(Fx::ONE, Fx::from_int(12));
            let mass = if is_root || children[i].len() > 1 {
                base.add_sat(Fx::from_int(4))
            } else {
                base
            };
            (
                RagdollShape::Capsule {
                    half_height,
                    radius,
                },
                span.scale_sat(Fx::ratio(1, 2)),
                quat_from_y_to(span),
                mass,
            )
        };
        let has_ancestor = ancestor_in(&bodies, bones, b.parent);
        let joint = has_ancestor.then(|| proposed_joint(id, span, limits));
        bodies.push(RagdollBodyDef {
            bone: id,
            shape,
            mass,
            local_offset,
            local_rot,
            joint,
            friction: Fx::ratio(3, 5),
            restitution: Fx::ZERO,
        });
    }
    let def = RagdollDef {
        bodies,
        filter: RAGDOLL_DEFAULT_FILTER,
        can_sleep: true,
        ccd: false,
    };
    def.validate(rig)?;
    Ok(def)
}

fn ancestor_in(bodies: &[RagdollBodyDef], bones: &[BoneData3d], mut cur: Option<Bone3dId>) -> bool {
    while let Some(p) = cur {
        if bodies.iter().any(|b| b.bone == p) {
            return true;
        }
        cur = bones.get(usize::from(p.0)).and_then(|b| b.parent);
    }
    false
}

fn bone_span(bones: &[BoneData3d], kids: &[usize]) -> Vec3Fx {
    if kids.len() == 1 {
        return bones[kids[0]].rest_pos;
    }
    let mut best = Vec3Fx::ZERO;
    let mut best_len = Fx::ZERO;
    for &c in kids {
        let p = bones[c].rest_pos;
        let l = p.length();
        let beats = (p.y > Fx::ZERO && (best.y <= Fx::ZERO || l > best_len))
            || (best.y <= Fx::ZERO && l > best_len);
        if beats {
            (best, best_len) = (p, l);
        }
    }
    best
}

fn proposed_joint(bone: Bone3dId, span: Vec3Fx, limits: Option<&JointLimits3d>) -> RagdollJoint {
    if let Some(limit) = limits.and_then(|l| l.get(bone)) {
        match *limit {
            JointLimit3d::Hinge { axis, min, max } => {
                return RagdollJoint::Hinge {
                    axis,
                    limits: Some([min, max]),
                };
            }
            JointLimit3d::SwingTwist { axis, swing, .. }
            | JointLimit3d::Oval { axis, swing, .. } => {
                let hi = swing.min(Angle::from_degrees(170));
                let lo = Angle(0u32.wrapping_sub(hi.0));
                return RagdollJoint::Hinge {
                    axis: perp_axis(axis),
                    limits: Some([lo, hi]),
                };
            }
        }
    }
    let dir = if span == Vec3Fx::ZERO {
        Vec3Fx::Y
    } else {
        span
    };
    RagdollJoint::Hinge {
        axis: perp_axis(dir),
        limits: Some([Angle::from_degrees(-60), Angle::from_degrees(60)]),
    }
}

pub(crate) fn perp_axis(dir: Vec3Fx) -> Vec3Fx {
    let u = dir.normalize_or_zero();
    if u == Vec3Fx::ZERO {
        return Vec3Fx::X;
    }
    for cand in [Vec3Fx::X, Vec3Fx::Z, Vec3Fx::Y] {
        if cand.dot(u).abs() < Fx::ratio(9, 10) {
            let perp = cand.sub_sat(u.scale_sat(cand.dot(u))).normalize_or_zero();
            if perp != Vec3Fx::ZERO {
                return perp;
            }
        }
    }
    Vec3Fx::X
}

pub(crate) fn quat_from_y_to(dir: Vec3Fx) -> QuatFx {
    let u = dir.normalize_or_zero();
    if u == Vec3Fx::ZERO || u.y >= Fx::ratio(999, 1000) {
        return QuatFx::IDENTITY;
    }
    if u.y <= Fx::ratio(-999, 1000) {
        return QuatFx::from_axis_angle(Vec3Fx::X, Angle::HALF_TURN);
    }
    let axis = Vec3Fx::Y.cross(u).normalize_or_zero();
    let angle = u.y.clamp(Fx::ONE.neg(), Fx::ONE).acos_angle();
    QuatFx::from_axis_angle(axis, angle)
}
