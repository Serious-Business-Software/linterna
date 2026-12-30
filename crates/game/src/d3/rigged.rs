//! Meshes with a skeleton that a game makes while it runs, such as a creature that grows:
//! [`DrawItem3d::RiggedMesh`](crate::d3::DrawItem3d::RiggedMesh) draws them in any pose.

use super::generated::{AtMost, GeneratedMesh3d};
use crate::prelude::*;
use crate::{HashState, StateHasher};
use alloc::collections::BTreeMap;
use alloc::sync::Arc;
use core::marker::PhantomData;
use fixed::{Affine3, Fx, QuatFx, StateHash, Vec3Fx, WorldPos3};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// The joints that move a position of a mesh, and how much each does. The weights count in proportion to their sum, so
/// they need not add up to 1. A joint with a weight of 0 does nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SkinWeights3d {
    /// Which matrices of the pose, counted from 0. A skeleton puts parents before their children, so list its bones that
    /// way, or their numbers change.
    pub joints: [u16; 4],
    pub weights: [Fx; 4],
}

impl SkinWeights3d {
    /// All of it from one joint.
    pub const fn one(joint: u16) -> SkinWeights3d {
        SkinWeights3d {
            joints: [joint, 0, 0, 0],
            weights: [Fx::ONE, Fx::ZERO, Fx::ZERO, Fx::ZERO],
        }
    }

    /// `part` of it, from 0 to 1, from `b` and the rest from `a`.
    pub fn between(a: u16, b: u16, part: Fx) -> SkinWeights3d {
        let part = part.max(Fx::ZERO).min(Fx::ONE);
        SkinWeights3d {
            joints: [a, b, 0, 0],
            weights: [Fx::ONE - part, part, Fx::ZERO, Fx::ZERO],
        }
    }

    /// The joints that do something.
    fn used(&self) -> impl Iterator<Item = u16> + '_ {
        let pairs = self.joints.iter().zip(&self.weights);
        pairs.filter(|(_, w)| **w > Fx::ZERO).map(|(j, _)| *j)
    }
}

/// Why [`RiggedMesh3d::new`] refused a skin.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SkinError3d {
    #[error("{count} skin weights for {positions} positions: give one for each position")]
    WrongLength { count: usize, positions: usize },
    #[error("the weights of position {at} are below 0 or all 0")]
    BadWeights { at: usize },
    #[error("{count} joints move this mesh, and one mesh can have {most}: split it into several")]
    TooManyJoints { count: usize, most: usize },
}

struct Checked {
    mesh: GeneratedMesh3d,
    skin: Vec<SkinWeights3d>,
    /// Every joint that moves a position, in order, and the box around the positions that it moves.
    joints: Vec<(u16, [Vec3Fx; 2])>,
    id: StateHash,
}

/// A mesh with a skin that was checked and does not change. Like a [`GeneratedMesh3d`], a clone shares its numbers. To
/// change the body of something that moves, draw another one in the same pose.
#[derive(Clone)]
pub struct RiggedMesh3d(Arc<Checked>);

impl RiggedMesh3d {
    /// The most different joints that can move one mesh.
    pub const MAX_JOINTS: usize = 64;

    /// Joins a mesh and the weights of each of its positions.
    pub fn new(
        mesh: GeneratedMesh3d,
        skin: Vec<SkinWeights3d>,
    ) -> Result<RiggedMesh3d, SkinError3d> {
        let places = &mesh.data().positions;
        let (count, positions) = (skin.len(), places.len());
        if count != positions {
            return Err(SkinError3d::WrongLength { count, positions });
        }
        let bad = |s: &SkinWeights3d| {
            s.weights.iter().any(|w| *w < Fx::ZERO) || s.used().next().is_none()
        };
        if let Some(at) = skin.iter().position(bad) {
            return Err(SkinError3d::BadWeights { at });
        }
        let mut boxes = BTreeMap::new();
        for (skin, &place) in skin.iter().zip(places) {
            for joint in skin.used() {
                grow(boxes.entry(joint).or_insert([place; 2]), place);
            }
        }
        let (count, most) = (boxes.len(), Self::MAX_JOINTS);
        if count > most {
            return Err(SkinError3d::TooManyJoints { count, most });
        }
        let mut h = StateHasher::new();
        h.write(&mesh);
        for s in &skin {
            s.joints.iter().for_each(|j| h.write_u32(u32::from(*j)));
            s.weights.iter().for_each(|w| h.write_fx(*w));
        }
        let (joints, id) = (boxes.into_iter().collect(), h.finish());
        Ok(RiggedMesh3d(Arc::new(Checked {
            mesh,
            skin,
            joints,
            id,
        })))
    }

    pub fn mesh(&self) -> &GeneratedMesh3d {
        &self.0.mesh
    }

    /// The weights of each position, in their order.
    pub fn skin(&self) -> &[SkinWeights3d] {
        &self.0.skin
    }

    /// The joints that move this mesh, in order and each once.
    pub fn joints(&self) -> impl ExactSizeIterator<Item = u16> + '_ {
        self.0.joints.iter().map(|(joint, _)| *joint)
    }

    /// Two opposite corners of an upright box around the mesh in a pose, whose matrices are those of
    /// [`DrawItem3d::RiggedMesh`](crate::d3::DrawItem3d::RiggedMesh). It can be larger than needed, but nothing sticks
    /// out. A joint that the pose does not have stays where it was.
    pub fn bounds(&self, pose: &[Affine3]) -> Option<[Vec3Fx; 2]> {
        let mut around: Option<[Vec3Fx; 2]> = None;
        for (joint, ends) in &self.0.joints {
            let bone = pose.get(usize::from(*joint));
            for corner in 0..8 {
                let pick = |axis: usize| ends[corner >> axis & 1];
                let place = Vec3Fx::new(pick(0).x, pick(1).y, pick(2).z);
                let place = bone.map_or(place, |bone| bone.apply(place));
                grow(around.get_or_insert([place; 2]), place);
            }
        }
        around
    }

    /// The middle and half the size of the upright box around the mesh in a pose, drawn at this place, turn and scale.
    pub fn box_at(
        &self,
        pose: &[Affine3],
        pos: WorldPos3,
        rot: QuatFx,
        scale: Vec3Fx,
    ) -> Option<(WorldPos3, Vec3Fx)> {
        Some(super::splats::box_at(self.bounds(pose)?, pos, rot, scale))
    }

    /// A number made from everything in it, as [`GeneratedMesh3d::id`] is.
    pub fn id(&self) -> StateHash {
        self.0.id
    }
}

fn grow([low, high]: &mut [Vec3Fx; 2], p: Vec3Fx) {
    *low = Vec3Fx::new(low.x.min(p.x), low.y.min(p.y), low.z.min(p.z));
    *high = Vec3Fx::new(high.x.max(p.x), high.y.max(p.y), high.z.max(p.z));
}

impl PartialEq for RiggedMesh3d {
    fn eq(&self, other: &Self) -> bool {
        let same = || self.mesh() == other.mesh() && self.skin() == other.skin();
        Arc::ptr_eq(&self.0, &other.0) || (self.id() == other.id() && same())
    }
}
impl Eq for RiggedMesh3d {}

impl core::fmt::Debug for RiggedMesh3d {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let (positions, joints) = (self.skin().len(), self.0.joints.len());
        write!(f, "RiggedMesh3d({positions} positions, {joints} joints)")
    }
}

/// Two words made from everything in it, as for a [`GeneratedMesh3d`].
impl HashState for RiggedMesh3d {
    fn hash(&self, h: &mut StateHasher) {
        h.write_u32(self.id().a);
        h.write_u32(self.id().b);
    }
}

/// The four joints of a position, and its weights as raw values.
type Row = ([u16; 4], [i32; 4]);

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    mesh: GeneratedMesh3d,
    #[serde(deserialize_with = "rows")]
    skin: Vec<Row>,
}

fn rows<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Row>, D::Error> {
    d.deserialize_seq(AtMost::<Row, { GeneratedMesh3d::MAX_VERTICES }>(
        PhantomData,
    ))
}

impl Serialize for RiggedMesh3d {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let row = |s: &SkinWeights3d| (s.joints, s.weights.map(|w| w.0));
        Saved {
            mesh: self.mesh().clone(),
            skin: self.skin().iter().map(row).collect(),
        }
        .serialize(s)
    }
}

impl<'de> Deserialize<'de> for RiggedMesh3d {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let Saved { mesh, skin } = Saved::deserialize(d)?;
        let weights = |(joints, weights): Row| SkinWeights3d {
            joints,
            weights: weights.map(Fx),
        };
        let skin = skin.into_iter().map(weights).collect();
        RiggedMesh3d::new(mesh, skin).map_err(serde::de::Error::custom)
    }
}
