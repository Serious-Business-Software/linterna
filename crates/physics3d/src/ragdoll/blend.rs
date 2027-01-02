//! Blending ragdolls back to animation and running partial ragdolls anchored to animated bones.

use super::runtime::{
    body_pose_from_bone, body_velocity, bone_world_poses, spawn_body, spawn_joints,
};
use super::{RagdollBodyEntry, RagdollDef, RagdollError, RagdollState};
use crate::backend::Physics3dBackend;
use fixed::{Fx, QuatFx, Vec3Fx};
use game::d3::Pose3d;
use skel3d::{Bone3dId, BoneTrs3d, Pose3dEval, SkeletonData3d};
use std::collections::BTreeSet;

/// Blends two evaluated poses by `alpha` (`0` = `from`, `1` = `to`), clamped to `[0, 1]`.
pub fn blend_poses(from: &Pose3dEval, to: &Pose3dEval, alpha: Fx) -> Pose3dEval {
    let t = alpha.clamp(Fx::ZERO, Fx::ONE);
    if t == Fx::ZERO {
        return from.clone();
    }
    if t == Fx::ONE {
        return to.clone();
    }
    let lerp_v = |a: Vec3Fx, b: Vec3Fx| a.add_sat(b.sub_sat(a).scale_sat(t));
    let mut out = to.clone();
    for (dst, src) in out.local.iter_mut().zip(&from.local) {
        *dst = BoneTrs3d {
            pos: lerp_v(src.pos, dst.pos),
            rot: src.rot.slerp(dst.rot, t),
            scale: lerp_v(src.scale, dst.scale),
        };
    }
    for (dst, &src) in out.morphs.iter_mut().zip(&from.morphs) {
        *dst = src.add_sat(dst.sub_sat(src).mul_sat(t));
    }
    out
}

/// Returns `root_bone` and all its descendant bones in topological order.
pub fn subtree_bones(rig: &SkeletonData3d, root_bone: Bone3dId) -> Vec<Bone3dId> {
    let bones = rig.bones();
    if usize::from(root_bone.0) >= bones.len() {
        return Vec::new();
    }
    let mut set = BTreeSet::from([root_bone]);
    let mut out = Vec::new();
    for (i, b) in bones.iter().enumerate() {
        let id = Bone3dId(i as u16);
        if id == root_bone || b.parent.is_some_and(|p| set.contains(&p)) {
            set.insert(id);
            out.push(id);
        }
    }
    out
}

impl RagdollState {
    /// Starts a partial ragdoll where only `dynamic_bones` become dynamic rigid bodies and any
    /// direct bodied parent of a dynamic bone becomes a kinematic anchor driven by the animation.
    #[allow(clippy::too_many_arguments)]
    pub fn start_partial<P: Physics3dBackend>(
        world: &mut P,
        rig: &SkeletonData3d,
        def: &RagdollDef,
        dynamic_bones: &[Bone3dId],
        prev_root: Pose3d,
        prev_pose: &Pose3dEval,
        curr_root: Pose3d,
        curr_pose: &Pose3dEval,
    ) -> Result<Self, RagdollError> {
        def.validate(rig)?;
        let dyn_set: BTreeSet<Bone3dId> = dynamic_bones.iter().copied().collect();
        let mut include = vec![false; def.bodies.len()];
        let mut is_dyn = vec![false; def.bodies.len()];
        let mut any_dyn = false;
        for (idx, b) in def.bodies.iter().enumerate() {
            if dyn_set.contains(&b.bone) {
                include[idx] = true;
                is_dyn[idx] = true;
                any_dyn = true;
            }
        }
        if !any_dyn {
            return Err(RagdollError::EmptyBodies);
        }
        for idx in 0..def.bodies.len() {
            if is_dyn[idx]
                && let Some(pidx) = def.parent_body_index(rig, idx)
                && !is_dyn[pidx]
            {
                include[pidx] = true;
            }
        }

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
        let mut poses = Vec::with_capacity(def.bodies.len());
        let mut rest_rots = Vec::with_capacity(def.bodies.len());

        for (idx, b) in def.bodies.iter().enumerate() {
            let bi = usize::from(b.bone.0);
            let p0 = body_pose_from_bone(prev_b[bi], b);
            let p1 = body_pose_from_bone(curr_b[bi], b);
            poses.push(p1);
            rest_rots.push(rest_b[bi].rotation.mul(b.local_rot));
            if include[idx] {
                let vel = body_velocity(p0, p1, tick_hz);
                let body = match spawn_body(world, b, def, p1, vel, is_dyn[idx]) {
                    Ok(id) => id,
                    Err(e) => {
                        state.remove(world);
                        return Err(e);
                    }
                };
                state.entries.push(RagdollBodyEntry {
                    bone: b.bone,
                    body,
                    dynamic: is_dyn[idx],
                });
            }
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

    /// Updates kinematic anchor bodies of a partial ragdoll to match the animation at this tick.
    /// Call before `world.step()`.
    #[allow(clippy::too_many_arguments)]
    pub fn sync_kinematic<P: Physics3dBackend>(
        &self,
        world: &mut P,
        rig: &SkeletonData3d,
        def: &RagdollDef,
        prev_root: Pose3d,
        prev_pose: &Pose3dEval,
        curr_root: Pose3d,
        curr_pose: &Pose3dEval,
    ) {
        if !self.entries.iter().any(|e| !e.dynamic) {
            return;
        }
        let prev_b = bone_world_poses(rig, prev_root, prev_pose);
        let curr_b = bone_world_poses(rig, curr_root, curr_pose);
        let hz = self.tick_hz.max(1);
        for entry in self.entries.iter().filter(|e| !e.dynamic) {
            let Some(bdef) = def.bodies.iter().find(|b| b.bone == entry.bone) else {
                continue;
            };
            let bi = usize::from(entry.bone.0);
            let p0 = body_pose_from_bone(prev_b[bi], bdef);
            let p1 = body_pose_from_bone(curr_b[bi], bdef);
            world.set_kinematic_target(entry.body, p1);
            world.set_body_velocity(entry.body, body_velocity(p0, p1, hz));
        }
    }

    /// Starts blending live physics bodies back to animation over `duration_ticks`.
    /// Does nothing if no physics bodies are active.
    pub fn begin_blend_back(&mut self, duration_ticks: u32) {
        if !self.is_active() {
            self.blend_elapsed = 0;
            self.blend_duration = 0;
            self.blend_snapshot = None;
            return;
        }
        self.blend_elapsed = 0;
        self.blend_duration = duration_ticks.max(1);
        self.blend_snapshot = None;
    }

    /// Removes the physics bodies now and blends from `snapshot` back to animation over
    /// `duration_ticks`.
    pub fn begin_blend_from_snapshot<P: Physics3dBackend>(
        &mut self,
        world: &mut P,
        snapshot: Pose3dEval,
        duration_ticks: u32,
    ) {
        self.remove(world);
        self.blend_elapsed = 0;
        self.blend_duration = duration_ticks.max(1);
        self.blend_snapshot = Some(snapshot);
    }

    pub fn is_blending(&self) -> bool {
        self.blend_duration > 0
    }

    /// Current blend weight toward animation in `[0, 1]`.
    pub fn blend_alpha(&self) -> Fx {
        if self.blend_duration == 0 {
            return if self.is_active() { Fx::ZERO } else { Fx::ONE };
        }
        let raw = ((i64::from(self.blend_elapsed) << 16) / i64::from(self.blend_duration))
            .clamp(0, i64::from(Fx::ONE.0));
        Fx(raw as i32)
    }

    /// Advances an active blend back to animation by one tick, removing physics bodies once done.
    pub fn step_blend<P: Physics3dBackend>(&mut self, world: &mut P) -> Fx {
        if self.blend_duration == 0 {
            return self.blend_alpha();
        }
        self.blend_elapsed = self
            .blend_elapsed
            .saturating_add(1)
            .min(self.blend_duration);
        let alpha = self.blend_alpha();
        if self.blend_elapsed >= self.blend_duration {
            self.remove(world);
            self.blend_elapsed = 0;
            self.blend_duration = 0;
            self.blend_snapshot = None;
            return Fx::ONE;
        }
        alpha
    }

    /// Evaluates the character pose for this tick, combining active physics bodies, snapshot
    /// recovery blending, and `anim_pose`.
    pub fn evaluate_pose<P: Physics3dBackend>(
        &self,
        world: &P,
        rig: &SkeletonData3d,
        def: &RagdollDef,
        root: Pose3d,
        anim_pose: &Pose3dEval,
    ) -> Pose3dEval {
        if !self.is_active() && self.blend_snapshot.is_none() {
            return anim_pose.clone();
        }
        let ragdoll_pose = match &self.blend_snapshot {
            Some(snap) => snap.clone(),
            None => self.read_pose(world, rig, def, root, anim_pose),
        };
        if self.blend_duration == 0 {
            ragdoll_pose
        } else {
            blend_poses(&ragdoll_pose, anim_pose, self.blend_alpha())
        }
    }
}

pub(crate) fn hash_pose(h: &mut game::StateHasher, p: &Pose3dEval) {
    h.write_u32(p.local.len() as u32);
    for l in &p.local {
        for v in [l.pos.x, l.pos.y, l.pos.z, l.scale.x, l.scale.y, l.scale.z] {
            h.write_fx(v);
        }
        for c in QuatFx::components_q30(l.rot) {
            h.write_i32(c);
        }
    }
    h.write_u32(p.morphs.len() as u32);
    p.morphs.iter().for_each(|&w| h.write_fx(w));
}
