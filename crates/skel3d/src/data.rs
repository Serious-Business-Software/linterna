use crate::timeline::{BoneTrs3d, ClipData3d, Event3dId};
use assets3d::{
    L3dSimBundle, MAX_MORPH_TARGETS, MAX_SKIN_JOINTS, ModelAsset3d, ModelSimData, RawClipAsset3d,
    SkinBindAsset3d, Socket3d,
};
use fixed::{Affine3, Fx, QuatFx, Vec3Fx};
use game::StateHasher;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeSet;
use thiserror::Error;

/// The most bones of a skeleton: as many as a [`Bone3dId`] can number. It only refuses broken files. The graphics card takes
/// 64 bones at a time, and packing a model cuts it into parts that need no more.
pub const MAX_BONES_3D: usize = MAX_SKIN_JOINTS;
const _: () = assert!(MAX_BONES_3D == u16::MAX as usize + 1);

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct Bone3dId(pub u16);

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct Clip3dId(pub u16);

impl From<u16> for Clip3dId {
    fn from(v: u16) -> Self {
        Self(v)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum Skel3dError {
    #[error("skeleton must contain at least one bone")]
    EmptySkeleton,
    #[error("skeleton has {count} bones, exceeding max {limit}")]
    TooManyBones { count: usize, limit: usize },
    #[error("bone hierarchy is invalid or cyclic")]
    InvalidBoneTree,
    #[error("morph target count {count} exceeds max {MAX_MORPH_TARGETS}")]
    InvalidMorphCount { count: usize },
    #[error("bone {bone} has a scale of 0 at rest, so nothing can be bound to it")]
    FlatBone { bone: usize },
    #[error("bone {} {problem}", bone.0)]
    BadJoint {
        bone: Bone3dId,
        problem: &'static str,
    },
    #[error(
        "the limits, springs or cloth are for a skeleton of {joints} joints, not one of {bones} bones"
    )]
    RulesOfAnother { joints: u32, bones: usize },
    #[error("model contains no skin")]
    NoSkin,
    #[error("animation track or tangent data is invalid")]
    InvalidTrack,
    #[error("invalid blend space: {problem}")]
    InvalidBlendSpace { problem: &'static str },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoneData3d {
    pub name: String,
    pub parent: Option<Bone3dId>,
    #[serde(with = "game::serde_vec3")]
    pub rest_pos: Vec3Fx,
    #[serde(with = "game::serde_quat")]
    pub rest_rot: QuatFx,
    #[serde(with = "game::serde_vec3")]
    pub rest_scale: Vec3Fx,
    #[serde(with = "affine3_serde")]
    pub inverse_bind: Affine3,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkeletonData3d {
    name: String,
    bones: Vec<BoneData3d>,
    joint_remap: Vec<Bone3dId>,
    #[serde(with = "affine3_serde")]
    root_transform: Affine3,
    morph_count: u16,
    #[serde(with = "fx_vec_serde")]
    default_morph_weights: Vec<Fx>,
    clips: Vec<ClipData3d>,
    events: Vec<String>,
    #[serde(default, with = "sockets_serde")]
    sockets: Vec<Socket3d>,
}

impl SkeletonData3d {
    pub fn new(bones: Vec<BoneData3d>) -> Result<Self, Skel3dError> {
        let count = bones.len();
        if count == 0 {
            return Err(Skel3dError::EmptySkeleton);
        }
        if count > MAX_BONES_3D {
            return Err(Skel3dError::TooManyBones {
                count,
                limit: MAX_BONES_3D,
            });
        }
        let pre_sorted = bones
            .iter()
            .enumerate()
            .all(|(i, b)| b.parent.is_none_or(|p| usize::from(p.0) < i));
        let (sorted, remap) = if pre_sorted {
            let remap = (0..count).map(|i| Bone3dId(i as u16)).collect();
            (bones, remap)
        } else {
            let (mut children, mut in_deg, mut ready) =
                (vec![Vec::new(); count], vec![0u8; count], BTreeSet::new());
            for (i, b) in bones.iter().enumerate() {
                match b.parent {
                    Some(Bone3dId(p)) => {
                        let pi = usize::from(p);
                        if pi >= count || pi == i {
                            return Err(Skel3dError::InvalidBoneTree);
                        }
                        children[pi].push(i);
                        in_deg[i] = 1;
                    }
                    None => {
                        ready.insert(i);
                    }
                }
            }
            let (mut order, mut remap) = (Vec::with_capacity(count), vec![Bone3dId(0); count]);
            while let Some(u) = ready.pop_first() {
                remap[u] = Bone3dId(order.len() as u16);
                order.push(u);
                for &c in &children[u] {
                    in_deg[c] -= 1;
                    if in_deg[c] == 0 {
                        ready.insert(c);
                    }
                }
            }
            if order.len() != count {
                return Err(Skel3dError::InvalidBoneTree);
            }
            let sorted = order
                .into_iter()
                .map(|orig| {
                    let mut b = bones[orig].clone();
                    b.parent = b.parent.map(|Bone3dId(p)| remap[usize::from(p)]);
                    b
                })
                .collect();
            (sorted, remap)
        };
        Ok(Self {
            name: String::new(),
            bones: sorted,
            joint_remap: remap,
            root_transform: Affine3::IDENTITY,
            morph_count: 0,
            default_morph_weights: Vec::new(),
            clips: Vec::new(),
            events: Vec::new(),
            sockets: Vec::new(),
        })
    }

    pub fn with_root_transform(mut self, root_transform: Affine3) -> Self {
        self.root_transform = root_transform;
        self
    }

    pub fn with_morph_defaults(mut self, weights: Vec<Fx>) -> Result<Self, Skel3dError> {
        if weights.len() > MAX_MORPH_TARGETS {
            return Err(Skel3dError::InvalidMorphCount {
                count: weights.len(),
            });
        }
        self.morph_count = weights.len() as u16;
        self.default_morph_weights = weights;
        Ok(self)
    }

    pub fn from_model(model: &ModelAsset3d) -> Result<Self, Skel3dError> {
        let (mut morph_count, mut defaults) = (0usize, Vec::new());
        for sm in &model.submeshes {
            if sm.morph_targets.len() > MAX_MORPH_TARGETS {
                return Err(Skel3dError::InvalidMorphCount {
                    count: sm.morph_targets.len(),
                });
            }
            if sm.morph_targets.len() > morph_count {
                morph_count = sm.morph_targets.len();
                defaults = sm.default_morph_weights.clone();
            }
        }
        Self::from_parts(
            &model.sim,
            &model.skins,
            &model.clips,
            morph_count,
            defaults,
        )
    }

    pub fn from_sim(bundle: &L3dSimBundle) -> Result<Self, Skel3dError> {
        Self::from_parts(
            &bundle.sim,
            &bundle.skins,
            &bundle.clips,
            usize::from(bundle.morph_count),
            bundle.default_morph_weights.clone(),
        )
    }

    fn from_parts(
        sim: &ModelSimData,
        skins: &[SkinBindAsset3d],
        clips: &[RawClipAsset3d],
        morph_count: usize,
        mut default_morph_weights: Vec<Fx>,
    ) -> Result<Self, Skel3dError> {
        let skin = skins.first().ok_or(Skel3dError::NoSkin)?;
        let bones = skin
            .joints
            .iter()
            .map(|j| BoneData3d {
                name: j.name.clone(),
                parent: j.parent.map(Bone3dId),
                rest_pos: j.rest_pos,
                rest_rot: j.rest_rot,
                rest_scale: j.rest_scale,
                inverse_bind: j.inverse_bind,
            })
            .collect();
        let mut skel = Self::new(bones)?.with_root_transform(skin.root_transform);
        skel.name = skin.name.clone();
        if morph_count > MAX_MORPH_TARGETS {
            return Err(Skel3dError::InvalidMorphCount { count: morph_count });
        }
        default_morph_weights.resize(morph_count, Fx::ZERO);
        skel.morph_count = morph_count as u16;
        skel.default_morph_weights = default_morph_weights;
        let sockets = sim
            .sockets
            .iter()
            .cloned()
            .map(|mut s| {
                s.bone = s.bone.and_then(|j| skel.mapped_bone(j)).map(|b| b.0);
                s
            })
            .collect();
        skel.with_sockets(sockets).with_clips(clips.to_vec())
    }

    pub fn with_clips(mut self, raw: Vec<RawClipAsset3d>) -> Result<Self, Skel3dError> {
        let mut events = self.events.clone();
        let mut intern = |name: &str| -> Event3dId {
            if let Some(i) = events.iter().position(|e| e == name) {
                Event3dId(i as u16)
            } else {
                let id = Event3dId(events.len() as u16);
                events.push(name.to_owned());
                id
            }
        };
        let mut clips = std::mem::take(&mut self.clips);
        for c in &raw {
            clips.push(ClipData3d::from_raw(
                c,
                &|j| self.mapped_bone(j),
                &mut intern,
            )?);
        }
        self.clips = clips;
        self.events = events;
        Ok(self)
    }

    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn bones(&self) -> &[BoneData3d] {
        &self.bones
    }
    pub fn bone_id(&self, name: &str) -> Option<Bone3dId> {
        self.bones
            .iter()
            .position(|b| b.name == name)
            .map(|i| Bone3dId(i as u16))
    }
    pub fn mapped_bone(&self, source_joint: u16) -> Option<Bone3dId> {
        self.joint_remap.get(usize::from(source_joint)).copied()
    }
    pub fn root_transform(&self) -> Affine3 {
        self.root_transform
    }
    pub fn morph_count(&self) -> usize {
        usize::from(self.morph_count)
    }
    pub fn default_morph_weights(&self) -> &[Fx] {
        &self.default_morph_weights
    }
    pub fn rest_local_trs(&self) -> Vec<BoneTrs3d> {
        self.bones
            .iter()
            .map(|b| BoneTrs3d {
                pos: b.rest_pos,
                rot: b.rest_rot,
                scale: b.rest_scale,
            })
            .collect()
    }
    pub fn setup_pose_eval(&self) -> crate::anim::Pose3dEval {
        let mut morphs = self.default_morph_weights.clone();
        morphs.resize(self.morph_count(), Fx::ZERO);
        crate::anim::Pose3dEval {
            local: self.rest_local_trs(),
            morphs,
            parents: self.bones.iter().map(|b| b.parent).collect(),
        }
    }
    pub fn clips(&self) -> &[ClipData3d] {
        &self.clips
    }
    pub fn clip(&self, id: Clip3dId) -> Option<&ClipData3d> {
        self.clips.get(usize::from(id.0))
    }
    pub fn clip_id(&self, name: &str) -> Option<Clip3dId> {
        self.clips
            .iter()
            .position(|c| c.name == name)
            .map(|i| Clip3dId(i as u16))
    }
    pub fn event_id(&self, name: &str) -> Option<Event3dId> {
        self.events
            .iter()
            .position(|e| e == name)
            .map(|i| Event3dId(i as u16))
    }
    pub fn with_sockets(mut self, sockets: Vec<Socket3d>) -> Self {
        self.sockets = sockets;
        self
    }
    pub fn sockets(&self) -> &[Socket3d] {
        &self.sockets
    }
    pub fn socket(&self, name: &str) -> Option<&Socket3d> {
        self.sockets.iter().find(|s| s.name == name)
    }
    pub fn event_name(&self, id: Event3dId) -> Option<&str> {
        self.events.get(usize::from(id.0)).map(String::as_str)
    }

    pub fn setup_world_transforms(&self) -> Vec<Affine3> {
        let mut world: Vec<Affine3> = Vec::with_capacity(self.bones.len());
        for b in &self.bones {
            let local = Affine3::from_trs(b.rest_pos, b.rest_rot, b.rest_scale);
            let w = match b.parent {
                Some(Bone3dId(p)) => world[usize::from(p)].then(local),
                None => self.root_transform.then(local),
            };
            world.push(w);
        }
        world
    }

    /// This skeleton with the `inverse_bind` of every bone worked out from the pose at rest, for a mesh that was made
    /// around that pose, such as a [`RiggedMesh3d`](game::d3::RiggedMesh3d). Set the root transform before.
    pub fn bound_at_rest(mut self) -> Result<Self, Skel3dError> {
        let rest = self.setup_world_transforms();
        for (bone, (data, at_rest)) in self.bones.iter_mut().zip(rest).enumerate() {
            data.inverse_bind = at_rest.inverse().ok_or(Skel3dError::FlatBone { bone })?;
        }
        Ok(self)
    }

    pub fn skinning_matrices(&self, world_bones: &[Affine3]) -> Vec<Affine3> {
        world_bones
            .iter()
            .zip(&self.bones)
            .map(|(w, b)| w.then(b.inverse_bind))
            .collect()
    }

    pub fn hash_into(&self, h: &mut StateHasher) {
        let wv = |h: &mut StateHasher, v: Vec3Fx| {
            [v.x, v.y, v.z].into_iter().for_each(|x| h.write_fx(x));
        };
        let wa = |h: &mut StateHasher, a: Affine3| {
            a.cols.into_iter().for_each(|c| wv(h, c));
            wv(h, a.translation);
        };
        h.write_u32(self.bones.len() as u32);
        wa(h, self.root_transform);
        for b in &self.bones {
            h.write_i32(b.parent.map_or(-1, |p| i32::from(p.0)));
            wv(h, b.rest_pos);
            b.rest_rot
                .components_q30()
                .into_iter()
                .for_each(|q| h.write_i32(q));
            wv(h, b.rest_scale);
            wa(h, b.inverse_bind);
        }
        h.write_u32(u32::from(self.morph_count));
        self.default_morph_weights
            .iter()
            .for_each(|&w| h.write_fx(w));
        h.write_u32(self.events.len() as u32);
        h.write_u32(self.clips.len() as u32);
        self.clips.iter().for_each(|c| c.hash_into(h));
        h.write_u32(self.sockets.len() as u32);
        for s in &self.sockets {
            h.write_u32(s.name.len() as u32);
            s.name.bytes().for_each(|b| h.write_u32(u32::from(b)));
            h.write_i32(s.bone.map_or(-1, i32::from));
            wv(h, s.local_pos);
            s.local_rot
                .components_q30()
                .into_iter()
                .for_each(|q| h.write_i32(q));
        }
    }
}

pub(crate) mod affine3_serde {
    use super::*;
    pub fn serialize<S: Serializer>(a: &Affine3, s: S) -> Result<S::Ok, S::Error> {
        let v = |c: Vec3Fx| [c.x.0, c.y.0, c.z.0];
        [v(a.cols[0]), v(a.cols[1]), v(a.cols[2]), v(a.translation)].serialize(s)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Affine3, D::Error> {
        let [c0, c1, c2, t] = <[[i32; 3]; 4]>::deserialize(d)?;
        let v = |a: [i32; 3]| Vec3Fx::new(Fx(a[0]), Fx(a[1]), Fx(a[2]));
        Ok(Affine3 {
            cols: [v(c0), v(c1), v(c2)],
            translation: v(t),
        })
    }
}

pub(crate) mod fx_vec_serde {
    use super::*;
    pub fn serialize<S: Serializer>(v: &[Fx], s: S) -> Result<S::Ok, S::Error> {
        v.iter().map(|x| x.0).collect::<Vec<_>>().serialize(s)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Fx>, D::Error> {
        Ok(Vec::<i32>::deserialize(d)?.into_iter().map(Fx).collect())
    }
}

mod sockets_serde {
    use super::*;
    type Tuple = (String, Option<u16>, [i32; 3], [i32; 4]);
    pub fn serialize<S: Serializer>(v: &[Socket3d], s: S) -> Result<S::Ok, S::Error> {
        let items: Vec<Tuple> = v
            .iter()
            .map(|k| {
                (
                    k.name.clone(),
                    k.bone,
                    [k.local_pos.x.0, k.local_pos.y.0, k.local_pos.z.0],
                    k.local_rot.components_q30(),
                )
            })
            .collect();
        items.serialize(s)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Socket3d>, D::Error> {
        Ok(Vec::<Tuple>::deserialize(d)?
            .into_iter()
            .map(|(name, bone, p, q)| Socket3d {
                name,
                bone,
                local_pos: Vec3Fx::new(Fx(p[0]), Fx(p[1]), Fx(p[2])),
                local_rot: QuatFx::from_q30_normalized(q[0], q[1], q[2], q[3]),
            })
            .collect())
    }
}
