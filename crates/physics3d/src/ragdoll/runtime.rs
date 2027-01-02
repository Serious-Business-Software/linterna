//! Starting ragdoll physics bodies from an animated pose and tick velocity.

use super::{RagdollBodyDef, RagdollDef, RagdollError, RagdollJoint};
use crate::backend::Physics3dBackend;
use crate::types::{
    Body3dDef, Body3dId, BodyKind3d, Collider3dDef, ColliderShape3d, Joint3dDef, Joint3dId,
    JointKind3d, Pose3, Velocity3,
};
use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx, isqrt_u128};
use game::{StateHasher, d3::Pose3d};
use serde::{Deserialize, Serialize};
use skel3d::{Bone3dId, BoneTrs3d, Pose3dEval, SkeletonData3d};

/// One spawned physics body linked to a skeleton bone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RagdollBodyEntry {
    pub bone: Bone3dId,
    pub body: Body3dId,
    pub dynamic: bool,
}

/// Runtime state of an active ragdoll in a [`Physics3dBackend`] world.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RagdollState {
    pub(crate) entries: Vec<RagdollBodyEntry>,
    pub(crate) joints: Vec<Joint3dId>,
    pub(crate) tick_hz: u32,
    #[serde(default)]
    pub(crate) blend_elapsed: u32,
    #[serde(default)]
    pub(crate) blend_duration: u32,
    #[serde(default)]
    pub(crate) blend_snapshot: Option<Pose3dEval>,
}

impl RagdollState {
    /// Spawns dynamic bodies and joints matching `(curr_root, curr_pose)` with per-body linear and
    /// angular velocity derived from `(prev_root, prev_pose)` over one tick.
    pub fn start<P: Physics3dBackend>(
        world: &mut P,
        rig: &SkeletonData3d,
        def: &RagdollDef,
        prev_root: Pose3d,
        prev_pose: &Pose3dEval,
        curr_root: Pose3d,
        curr_pose: &Pose3dEval,
    ) -> Result<Self, RagdollError> {
        def.validate(rig)?;
        let tick_hz = world.config().tick_hz.max(1);
        let prev_b = bone_world_poses(rig, prev_root, prev_pose);
        let curr_b = bone_world_poses(rig, curr_root, curr_pose);
        let rest_b = bone_world_poses(rig, Pose3d::default(), &rig.setup_pose_eval());
        let mut state = Self {
            entries: Vec::new(),
            joints: Vec::new(),
            tick_hz,
            blend_elapsed: 0,
            blend_duration: 0,
            blend_snapshot: None,
        };
        let (mut poses, mut rest_rots) = (Vec::new(), Vec::new());
        for b in &def.bodies {
            let bi = usize::from(b.bone.0);
            let p0 = body_pose_from_bone(prev_b[bi], b);
            let p1 = body_pose_from_bone(curr_b[bi], b);
            let body = match spawn_body(world, b, def, p1, body_velocity(p0, p1, tick_hz), true) {
                Ok(id) => id,
                Err(e) => {
                    state.remove(world);
                    return Err(e);
                }
            };
            state.entries.push(RagdollBodyEntry {
                bone: b.bone,
                body,
                dynamic: true,
            });
            poses.push(p1);
            rest_rots.push(rest_b[bi].rotation.mul(b.local_rot));
        }
        match spawn_joints(
            world,
            rig,
            def,
            &state.entries,
            (&curr_b, &poses, &rest_rots),
        ) {
            Ok(joints) => {
                state.joints = joints;
                Ok(state)
            }
            Err(e) => {
                state.remove(world);
                Err(e)
            }
        }
    }

    /// Removes every spawned joint and body from `world` and clears any active recovery blend.
    pub fn remove<P: Physics3dBackend>(&mut self, world: &mut P) {
        self.joints
            .drain(..)
            .for_each(|j| _ = world.remove_joint(j));
        self.entries
            .drain(..)
            .for_each(|e| _ = world.remove_body(e.body));
        self.blend_elapsed = 0;
        self.blend_duration = 0;
        self.blend_snapshot = None;
    }

    pub fn entries(&self) -> &[RagdollBodyEntry] {
        &self.entries
    }
    pub fn joints(&self) -> &[Joint3dId] {
        &self.joints
    }
    pub fn is_active(&self) -> bool {
        !self.entries.is_empty()
    }
    pub fn body_for_bone(&self, bone: Bone3dId) -> Option<Body3dId> {
        self.entries.iter().find(|e| e.bone == bone).map(|e| e.body)
    }
    pub fn hash_into(&self, h: &mut StateHasher) {
        h.write_u32(self.tick_hz);
        h.write_u32(self.entries.len() as u32);
        for e in &self.entries {
            h.write_u32(u32::from(e.bone.0) | (u32::from(e.dynamic) << 16));
            h.write_u32((e.body.0 >> 32) as u32);
            h.write_u32(e.body.0 as u32);
        }
        h.write_u32(self.joints.len() as u32);
        for j in &self.joints {
            h.write_u32((j.0 >> 32) as u32);
            h.write_u32(j.0 as u32);
        }
        h.write_u32(self.blend_elapsed);
        h.write_u32(self.blend_duration);
        h.write_u32(u32::from(self.blend_snapshot.is_some()));
        if let Some(ref snap) = self.blend_snapshot {
            super::blend::hash_pose(h, snap);
        }
    }
}

pub(crate) fn spawn_body<P: Physics3dBackend>(
    world: &mut P,
    b: &RagdollBodyDef,
    def: &RagdollDef,
    pose: Pose3,
    velocity: Velocity3,
    dynamic: bool,
) -> Result<Body3dId, RagdollError> {
    let kind = if dynamic {
        BodyKind3d::Dynamic {
            mass: b.mass,
            ccd: def.ccd,
            can_sleep: def.can_sleep,
        }
    } else {
        BodyKind3d::Kinematic
    };
    let body = world.add_body(Body3dDef {
        kind,
        pose,
        velocity,
    });
    if dynamic {
        let shape = ColliderShape3d::Convex(b.shape.to_convex());
        let ok = world.add_collider(Collider3dDef {
            body,
            local_pos: Vec3Fx::ZERO,
            local_rot: QuatFx::IDENTITY,
            shape,
            filter: def.filter,
            friction: b.friction,
            restitution: b.restitution,
            is_sensor: false,
        });
        if ok.is_none() {
            world.remove_body(body);
            return Err(RagdollError::BodySpawnFailed { bone: b.bone });
        }
    }
    Ok(body)
}

pub(crate) fn spawn_joints<P: Physics3dBackend>(
    world: &mut P,
    rig: &SkeletonData3d,
    def: &RagdollDef,
    entries: &[RagdollBodyEntry],
    (curr_bones, poses, rest_rots): (&[Pose3], &[Pose3], &[QuatFx]),
) -> Result<Vec<Joint3dId>, RagdollError> {
    let mut joints = Vec::new();
    for (idx, b) in def.bodies.iter().enumerate() {
        let (Some(jk), Some(pidx)) = (b.joint, def.parent_body_index(rig, idx)) else {
            continue;
        };
        let find = |bone| entries.iter().find(|e| e.bone == bone);
        let (Some(ea), Some(eb)) = (find(def.bodies[pidx].bone), find(b.bone)) else {
            continue;
        };
        if !ea.dynamic && !eb.dynamic {
            continue;
        }
        let (pa, pb, cb) = (poses[pidx], poses[idx], curr_bones[usize::from(b.bone.0)]);
        let inv_a = pa.rotation.conjugate();
        let kind = match jk {
            RagdollJoint::Ball => JointKind3d::Ball,
            RagdollJoint::Fixed => JointKind3d::Fixed,
            RagdollJoint::Hinge { axis, limits } => {
                let axis_a = inv_a
                    .rotate(cb.rotation.rotate(axis).normalize_or_zero())
                    .normalize_or_zero();
                let limits = limits.map(|l| {
                    let rr = rest_rots[pidx].conjugate().mul(rest_rots[idx]);
                    shift_limits(l, inv_a.mul(pb.rotation).mul(rr.conjugate()), axis_a)
                });
                JointKind3d::Hinge {
                    axis: axis_a,
                    limits,
                }
            }
        };
        let j = world.add_joint(Joint3dDef {
            body_a: ea.body,
            body_b: eb.body,
            anchor_a: inv_a.rotate(pa.position.delta_to(cb.position)),
            anchor_b: b.local_rot.conjugate().rotate(b.local_offset.neg()),
            kind,
        });
        let Some(jid) = j else {
            for prev in joints {
                world.remove_joint(prev);
            }
            return Err(RagdollError::JointSpawnFailed { bone: b.bone });
        };
        joints.push(jid);
    }
    Ok(joints)
}

pub(crate) fn root_rotation(rt: Affine3) -> QuatFx {
    match rt == Affine3::IDENTITY {
        true => QuatFx::IDENTITY,
        false => QuatFx::look_rotation(rt.cols[2].neg(), rt.cols[1]),
    }
}

pub(crate) fn bone_world_poses(
    rig: &SkeletonData3d,
    root: Pose3d,
    pose: &Pose3dEval,
) -> Vec<Pose3> {
    let (bones, rt, rt_rot) = (
        rig.bones(),
        rig.root_transform(),
        root_rotation(rig.root_transform()),
    );
    let mut chain: Vec<(Affine3, QuatFx)> = Vec::with_capacity(bones.len());
    bones
        .iter()
        .enumerate()
        .map(|(i, b)| {
            let l = pose.local.get(i).copied().unwrap_or(BoneTrs3d {
                pos: b.rest_pos,
                rot: b.rest_rot,
                scale: b.rest_scale,
            });
            let local = Affine3::from_trs(l.pos, l.rot, l.scale);
            let (aff, rot) = match b.parent {
                Some(Bone3dId(p)) => (
                    chain[usize::from(p)].0.then(local),
                    chain[usize::from(p)].1.mul(l.rot),
                ),
                None => (rt.then(local), rt_rot.mul(l.rot)),
            };
            chain.push((aff, rot));
            Pose3 {
                position: root.pos.offset(root.rot.rotate(aff.translation)).rebase(),
                rotation: root.rot.mul(rot),
            }
        })
        .collect()
}

pub(crate) fn body_pose_from_bone(bone: Pose3, b: &RagdollBodyDef) -> Pose3 {
    let position = bone
        .position
        .offset(bone.rotation.rotate(b.local_offset))
        .rebase();
    Pose3 {
        position,
        rotation: bone.rotation.mul(b.local_rot),
    }
}

pub(crate) fn body_velocity(p0: Pose3, p1: Pose3, tick_hz: u32) -> Velocity3 {
    let linear = p0
        .position
        .delta_to(p1.position)
        .scale_sat(Fx::from_int(tick_hz as i32));
    let [qx, qy, qz, qw] = p1.rotation.mul(p0.rotation.conjugate()).components_q30();
    let v_sq: u128 = [qx, qy, qz]
        .into_iter()
        .map(|c| i128::from(c).unsigned_abs().pow(2))
        .sum();
    let sin_half = isqrt_u128(v_sq);
    if sin_half <= 256 {
        return Velocity3 {
            linear,
            angular: Vec3Fx::ZERO,
        };
    }
    let half = Angle::atan2(Fx((sin_half >> 14) as i32), Fx(qw >> 14));
    let omega = ((i128::from(half.0) * 2 * 411_775 * i128::from(tick_hz)) >> 32)
        .clamp(i128::from(i32::MIN), i128::from(i32::MAX)) as i32;
    let c = |v: i32| Fx(((i128::from(v) * i128::from(omega)) / i128::from(sin_half)) as i32);
    Velocity3 {
        linear,
        angular: Vec3Fx::new(c(qx), c(qy), c(qz)),
    }
}

fn shift_limits(lims: [Angle; 2], q: QuatFx, axis: Vec3Fx) -> [Angle; 2] {
    let [x, y, z, w] = q.components_q30();
    let dot = i128::from(x) * i128::from(axis.x.0)
        + i128::from(y) * i128::from(axis.y.0)
        + i128::from(z) * i128::from(axis.z.0);
    let half = Angle::atan2(Fx(((dot >> 16) >> 14) as i32), Fx(w >> 14));
    let cur = Angle::ZERO.shortest_delta(Angle(half.0.wrapping_shl(1)));
    let bound = Angle::ZERO.shortest_delta(Angle::from_degrees(179));
    let lo = i64::from(lims[0].0 as i32);
    let hi = if lims[1] == Angle::HALF_TURN {
        1i64 << 31
    } else {
        i64::from(lims[1].0 as i32)
    };
    let a = (lo - cur).clamp(-bound, bound);
    let b = (hi - cur).clamp(-bound, bound);
    [Angle(a.min(b) as i32 as u32), Angle(a.max(b) as i32 as u32)]
}
