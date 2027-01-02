use crate::anim::{AnimState3d, FiredEvent3d, Pose3dEval};
use crate::data::{Bone3dId, SkeletonData3d};
use assets3d::EquipmentSet3d;
use fixed::{Affine3, Fx, QuatFx, Vec3Fx};
use game::StateHasher;
use game::d3::{DrawItem3d, DrawList3d, DrawSlice3d, Mesh3dId, Pose3d};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub fn select_top_8_morphs(weights: &[Fx]) -> [(u16, Fx); 8] {
    let cap = weights.len().min(usize::from(u16::MAX));
    let mut out = [(0u16, Fx::ZERO); 8];
    // Seed from the earliest indices, then visit later candidates from
    // the end so ascending magnitudes also establish a high cutoff early.
    let seed = cap.min(out.len());
    for (i, &weight) in weights[..seed].iter().enumerate() {
        let mut slot = i;
        while slot > 0 && weight.0.unsigned_abs() > out[slot - 1].1.0.unsigned_abs() {
            out[slot] = out[slot - 1];
            slot -= 1;
        }
        out[slot] = (i as u16, weight);
    }
    for i in (seed..cap).rev() {
        let magnitude = weights[i].0.unsigned_abs();
        let beats = |(id, w): (u16, Fx)| {
            magnitude > w.0.unsigned_abs()
                || (magnitude == w.0.unsigned_abs() && i < usize::from(id))
        };
        if !beats(out[7]) {
            continue;
        }
        let mut slot = 7;
        while slot > 0 && beats(out[slot - 1]) {
            out[slot] = out[slot - 1];
            slot -= 1;
        }
        out[slot] = (i as u16, weights[i]);
    }
    out
}

/// All children need their parent's world matrix before inverse binds are applied.
fn fill_skin(pose: &Pose3dEval, rig: &SkeletonData3d, world: &mut [Affine3]) {
    let count = world.len();
    for (i, b) in rig.bones()[..count].iter().enumerate() {
        let l = pose.local[i];
        let local = Affine3::from_trs(l.pos, l.rot, l.scale);
        let w = match b.parent {
            Some(Bone3dId(p)) => world[usize::from(p)].then(local),
            None => rig.root_transform().then(local),
        };
        world[i] = w;
    }
    for (matrix, b) in world.iter_mut().zip(rig.bones()) {
        *matrix = matrix.then(b.inverse_bind);
    }
}

fn append_skin(pose: &Pose3dEval, rig: &SkeletonData3d, out: &mut DrawList3d) -> DrawSlice3d {
    let len = rig
        .bones()
        .len()
        .min(pose.local.len())
        .min(usize::from(u16::MAX));
    let (slice, matrices) = out.reserve_skin_pose(len as u16);
    fill_skin(pose, rig, matrices);
    slice
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Skeleton3d {
    pub anim: AnimState3d,
    pub equipment_mask: u64,
    #[serde(with = "morph_overrides_serde")]
    morph_overrides: BTreeMap<u16, Fx>,
    pose_override: Option<Pose3dEval>,
}

impl Default for Skeleton3d {
    fn default() -> Self {
        Self::new()
    }
}

impl Skeleton3d {
    pub fn new() -> Self {
        Self {
            anim: AnimState3d::new(),
            equipment_mask: u64::MAX,
            morph_overrides: BTreeMap::new(),
            pose_override: None,
        }
    }

    pub fn set_equipment_group(&mut self, group: u8, active: bool) {
        if group >= 64 {
            return;
        }
        let bit = 1u64 << group;
        if active {
            self.equipment_mask |= bit;
        } else {
            self.equipment_mask &= !bit;
        }
    }

    pub fn set_equipment_sets(&mut self, sets: &[EquipmentSet3d], active_ids: &[&str]) {
        let mut mask = 0u64;
        for set in sets {
            if set.group < 64 && active_ids.contains(&set.id.as_str()) {
                mask |= 1u64 << set.group;
            }
        }
        self.equipment_mask = mask;
    }

    pub fn set_morph(&mut self, index: u16, weight: Fx) {
        self.morph_overrides.insert(index, weight);
    }

    pub fn clear_morphs(&mut self) {
        self.morph_overrides.clear();
    }

    pub fn set_pose_override(&mut self, pose: Option<Pose3dEval>) {
        self.pose_override = pose;
    }

    pub fn step(
        &mut self,
        rig: &SkeletonData3d,
        tick_rate: u32,
        out_events: &mut Vec<FiredEvent3d>,
    ) {
        self.pose_override = None;
        self.anim.step(rig, tick_rate, out_events);
    }

    pub fn evaluate(&self, rig: &SkeletonData3d) -> Pose3dEval {
        let mut pose = self
            .pose_override
            .clone()
            .unwrap_or_else(|| self.anim.evaluate(rig));
        for (&idx, &w) in &self.morph_overrides {
            if let Some(slot) = pose.morphs.get_mut(usize::from(idx)) {
                *slot = w;
            }
        }
        pose
    }

    pub fn socket_world_pose(
        &self,
        rig: &SkeletonData3d,
        root: Pose3d,
        name: &str,
    ) -> Option<Pose3d> {
        let sock = rig.socket(name)?;
        let pose = self.evaluate(rig);
        let (bone_aff, bone_rot) = match sock.bone {
            Some(b) if usize::from(b) < pose.local.len() => pose.world_trs(Bone3dId(b)),
            _ => (Affine3::IDENTITY, QuatFx::IDENTITY),
        };
        let rt = rig.root_transform();
        let skel_aff = rt.then(bone_aff).then(Affine3::from_trs(
            sock.local_pos,
            sock.local_rot,
            Vec3Fx::ONE,
        ));
        let root_rot = if rt == Affine3::IDENTITY {
            QuatFx::IDENTITY
        } else {
            QuatFx::look_rotation(rt.cols[2].neg(), rt.cols[1])
        };
        Some(Pose3d {
            pos: root.pos.offset(root.rot.rotate(skel_aff.translation)),
            rot: root.rot.mul(root_rot.mul(bone_rot.mul(sock.local_rot))),
        })
    }

    /// The matrix of each joint for what this character is doing now, for a mesh or a cloud of splats that was packed with
    /// the model of `rig`.
    pub fn skin_matrices(&self, rig: &SkeletonData3d) -> Vec<Affine3> {
        let pose = self.drawing_pose(rig);
        let mut matrices = vec![Affine3::IDENTITY; rig.bones().len().min(pose.local.len())];
        fill_skin(&pose, rig, &mut matrices);
        matrices
    }

    fn drawing_pose(&self, rig: &SkeletonData3d) -> std::borrow::Cow<'_, Pose3dEval> {
        if self.morph_overrides.is_empty()
            && let Some(pose) = &self.pose_override
        {
            return std::borrow::Cow::Borrowed(pose);
        }
        std::borrow::Cow::Owned(self.evaluate(rig))
    }

    /// Puts those matrices into a draw list, for the `skin_pose` of an item.
    pub fn skin_pose(&self, rig: &SkeletonData3d, out: &mut DrawList3d) -> DrawSlice3d {
        append_skin(&self.drawing_pose(rig), rig, out)
    }

    pub fn draw(
        &self,
        id: u32,
        root: Pose3d,
        scale: Vec3Fx,
        mesh: Mesh3dId,
        rig: &SkeletonData3d,
        out: &mut DrawList3d,
    ) {
        let pose = self.drawing_pose(rig);
        let top8 = select_top_8_morphs(&pose.morphs);
        let skin_pose = append_skin(&pose, rig, out);
        let morph_weights = out.alloc_morphs(&top8);
        out.push(
            id,
            DrawItem3d::SkinnedMesh {
                pose: root,
                scale,
                mesh,
                group_mask: self.equipment_mask,
                skin_pose,
                morph_weights,
                material_override: None,
                cast_shadows: true,
            },
        );
    }

    pub fn hash_into(&self, h: &mut StateHasher) {
        self.anim.hash_into(h);
        h.write_u32((self.equipment_mask & 0xFFFF_FFFF) as u32);
        h.write_u32((self.equipment_mask >> 32) as u32);
        h.write_u32(self.morph_overrides.len() as u32);
        for (&idx, &w) in &self.morph_overrides {
            h.write_u32(u32::from(idx));
            h.write_fx(w);
        }
        h.write_u32(u32::from(self.pose_override.is_some()));
        if let Some(ref p) = self.pose_override {
            h.write_u32(p.local.len() as u32);
            for l in &p.local {
                [l.pos.x, l.pos.y, l.pos.z, l.scale.x, l.scale.y, l.scale.z]
                    .into_iter()
                    .for_each(|v| h.write_fx(v));
                l.rot
                    .components_q30()
                    .into_iter()
                    .for_each(|q| h.write_i32(q));
            }
            h.write_u32(p.morphs.len() as u32);
            p.morphs.iter().for_each(|&w| h.write_fx(w));
        }
    }
}

mod morph_overrides_serde {
    use super::*;
    use serde::{Deserializer, Serializer};
    pub fn serialize<S: Serializer>(v: &BTreeMap<u16, Fx>, s: S) -> Result<S::Ok, S::Error> {
        let items: Vec<(u16, i32)> = v.iter().map(|(&k, &w)| (k, w.0)).collect();
        items.serialize(s)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<BTreeMap<u16, Fx>, D::Error> {
        Ok(Vec::<(u16, i32)>::deserialize(d)?
            .into_iter()
            .map(|(k, w)| (k, Fx(w)))
            .collect())
    }
}
