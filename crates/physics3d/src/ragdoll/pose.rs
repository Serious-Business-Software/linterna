//! Reading skeleton poses back from ragdoll physics bodies, including bones without a body.

use super::runtime::root_rotation;
use super::{RagdollBodyDef, RagdollDef, RagdollState};
use crate::backend::Physics3dBackend;
use crate::types::Pose3;
use fixed::{Affine3, QuatFx, Vec3Fx};
use game::d3::Pose3d;
use skel3d::{Bone3dId, BoneTrs3d, Pose3dEval, SkeletonData3d};

impl RagdollState {
    /// Reads a full [`Pose3dEval`] from the active dynamic bodies, expressed relative to `root`.
    ///
    /// Bones without a dynamic body keep their local transform from `fallback` and inherit the
    /// motion of any bodied ancestor. Morph weights are preserved from `fallback`.
    pub fn read_pose<P: Physics3dBackend>(
        &self,
        world: &P,
        rig: &SkeletonData3d,
        def: &RagdollDef,
        root: Pose3d,
        fallback: &Pose3dEval,
    ) -> Pose3dEval {
        let bones = rig.bones();
        let mut out = if fallback.local.len() < bones.len() {
            rig.setup_pose_eval()
        } else {
            fallback.clone()
        };
        let rt = rig.root_transform();
        let rt_rot = root_rotation(rt);
        let inv_rt = rt.inverse().unwrap_or(Affine3::IDENTITY);
        let rt_ident = rt == Affine3::IDENTITY;
        let inv_root_rot = root.rot.conjugate();
        let mut chain: Vec<(Affine3, QuatFx, bool)> = Vec::with_capacity(bones.len());

        for (i, b) in bones.iter().enumerate() {
            let bone_id = Bone3dId(i as u16);
            if let Some((bdef, st)) = self.dynamic_body_state(world, def, bone_id) {
                let (bw_pos, bw_rot) = bone_pose_from_body(st, bdef);
                let char_pos = inv_root_rot.rotate(root.pos.delta_to(bw_pos));
                let char_rot = inv_root_rot.mul(bw_rot);
                let (local_pos, local_rot) = match b.parent {
                    Some(Bone3dId(p)) => {
                        let (p_aff, p_rot, p_scaled) = chain[usize::from(p)];
                        let pos = if p_scaled {
                            p_aff
                                .inverse()
                                .map_or(out.local[i].pos, |inv| inv.apply(char_pos))
                        } else {
                            p_rot
                                .conjugate()
                                .rotate(char_pos.sub_sat(p_aff.translation))
                        };
                        (pos, p_rot.conjugate().mul(char_rot))
                    }
                    None if rt_ident => (char_pos, char_rot),
                    None => (inv_rt.apply(char_pos), rt_rot.conjugate().mul(char_rot)),
                };
                out.local[i] = BoneTrs3d {
                    pos: local_pos,
                    rot: local_rot,
                    scale: out.local[i].scale,
                };
            }
            let l = out.local[i];
            let local = Affine3::from_trs(l.pos, l.rot, l.scale);
            let self_scaled = l.scale != Vec3Fx::ONE;
            let (aff, rot, scaled) = match b.parent {
                Some(Bone3dId(p)) => {
                    let (pa, pr, ps) = chain[usize::from(p)];
                    (pa.then(local), pr.mul(l.rot), ps || self_scaled)
                }
                None => (rt.then(local), rt_rot.mul(l.rot), !rt_ident || self_scaled),
            };
            chain.push((aff, rot, scaled));
        }
        out
    }

    /// World pose of the root-most dynamic ragdoll body's bone, or `None` if no dynamic body exists.
    pub fn root_pose<P: Physics3dBackend>(&self, world: &P, def: &RagdollDef) -> Option<Pose3d> {
        let entry = self
            .entries
            .iter()
            .filter(|e| e.dynamic)
            .min_by_key(|e| e.bone)?;
        let bdef = def.bodies.iter().find(|b| b.bone == entry.bone)?;
        let st = world.body_state(entry.body)?;
        let (pos, rot) = bone_pose_from_body(st.pose, bdef);
        Some(Pose3d { pos, rot })
    }

    fn dynamic_body_state<'a, P: Physics3dBackend>(
        &self,
        world: &P,
        def: &'a RagdollDef,
        bone: Bone3dId,
    ) -> Option<(&'a RagdollBodyDef, Pose3)> {
        let entry = self.entries.iter().find(|e| e.bone == bone && e.dynamic)?;
        let bdef = def.bodies.iter().find(|b| b.bone == bone)?;
        let st = world.body_state(entry.body)?;
        Some((bdef, st.pose))
    }
}

pub(crate) fn bone_pose_from_body(
    body: Pose3,
    bdef: &RagdollBodyDef,
) -> (fixed::WorldPos3, QuatFx) {
    let bone_rot = body.rotation.mul(bdef.local_rot.conjugate());
    let bone_pos = body
        .position
        .offset(bone_rot.rotate(bdef.local_offset).neg())
        .rebase();
    (bone_pos, bone_rot)
}
