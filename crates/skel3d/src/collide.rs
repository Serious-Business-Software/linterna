//! Bodies that push spring bones out (joint limits and springs contract, JSP-37 to JSP-43, JSP-47).

use crate::data::{Bone3dId, Skel3dError, SkeletonData3d};
use crate::limits::check_bones;
use crate::springs::SpringRig3d;
use fixed::{Affine3, Fx, Vec3Fx};
use game::StateHasher;
use serde::{Deserialize, Serialize};

/// A sphere or a capsule on a bone, which keeps the ends of springs out. It goes where the clips and inverse kinematics put
/// its bone. A spring that turns that bone, or one above it, does not take it along.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpringCollider3d {
    pub bone: Bone3dId,
    /// The middle of a sphere, or of one end of a capsule, in the bone's own space.
    #[serde(with = "game::serde_vec3")]
    pub from: Vec3Fx,
    /// The middle of the capsule's other end. The same as `from` for a sphere.
    #[serde(with = "game::serde_vec3")]
    pub to: Vec3Fx,
    /// Above 0, in the bone's own space, where the scales of the rest pose count and those of clips do not.
    #[serde(with = "game::serde_fx")]
    pub radius: Fx,
    /// A bit for each group that it is in. It pushes the springs that have one of them in [`SpringFeel3d::groups`].
    pub groups: u32,
}

impl SpringCollider3d {
    /// A sphere in the first group, bit 0.
    pub fn sphere(bone: Bone3dId, at: Vec3Fx, radius: Fx) -> Self {
        Self::capsule(bone, at, at, radius)
    }

    /// A capsule in the first group, bit 0.
    pub fn capsule(bone: Bone3dId, from: Vec3Fx, to: Vec3Fx, radius: Fx) -> Self {
        Self {
            bone,
            from,
            to,
            radius,
            groups: 1,
        }
    }

    pub fn in_groups(self, groups: u32) -> Self {
        Self { groups, ..self }
    }
}

/// What a spring feels of the world around it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpringFeel3d {
    /// A bone that has a spring.
    pub bone: Bone3dId,
    /// How thick the end of the bone is, 0 or more, in the bone's own space as [`SpringCollider3d::radius`] is.
    #[serde(with = "game::serde_fx")]
    pub radius: Fx,
    /// A bit for each group of colliders that pushes it. Those on the bone itself or below it never do.
    pub groups: u32,
}

impl SpringFeel3d {
    /// Nothing: no colliders and no thickness.
    pub fn new(bone: Bone3dId) -> Self {
        Self {
            bone,
            radius: Fx::ZERO,
            groups: 0,
        }
    }
}

/// `length` of the bone's own space in the skeleton's, at rest. Of three different scales the largest counts.
fn at_rest(place: Affine3, length: Fx) -> Fx {
    let along = |axis: Vec3Fx| place.apply_vector(axis.scale_sat(length)).length();
    [Vec3Fx::X, Vec3Fx::Y, Vec3Fx::Z]
        .map(along)
        .into_iter()
        .max()
        .unwrap_or(length)
}

fn hangs_on(rig: &SkeletonData3d, bone: Bone3dId, above: Bone3dId) -> bool {
    let up = |b: &Bone3dId| rig.bones()[usize::from(b.0)].parent;
    std::iter::successors(Some(bone), up).any(|b| b == above)
}

impl SpringRig3d {
    /// Sets what some of the springs feel. The others stay as they are.
    pub fn feeling(
        mut self,
        rig: &SkeletonData3d,
        feels: impl IntoIterator<Item = SpringFeel3d>,
    ) -> Result<Self, Skel3dError> {
        let mut feels: Vec<SpringFeel3d> = feels.into_iter().collect();
        feels.sort_by_key(|f| f.bone);
        check_bones(rig, feels.iter().map(|f| f.bone))?;
        let rest = rig.setup_pose_eval();
        for f in feels {
            let bone = f.bone;
            let bad = |problem| Skel3dError::BadJoint { bone, problem };
            if f.radius < Fx::ZERO {
                return Err(bad("has a spring with a radius below 0"));
            }
            let spring = self.springs.iter_mut().find(|s| s.bone == bone);
            let spring = spring.ok_or_else(|| bad("has no spring that could feel anything"))?;
            spring.radius = at_rest(rest.world_trs(bone).0, f.radius);
            spring.groups = f.groups;
        }
        self.meet(rig);
        Ok(self)
    }

    /// Puts these in the place of the colliders that it had. A bone can have several.
    pub fn with_colliders(
        mut self,
        rig: &SkeletonData3d,
        colliders: impl IntoIterator<Item = SpringCollider3d>,
    ) -> Result<Self, Skel3dError> {
        self.colliders = colliders.into_iter().collect();
        self.colliders.sort_by_key(|c| c.bone);
        let rest = rig.setup_pose_eval();
        for c in &mut self.colliders {
            let bone = c.bone;
            check_bones(rig, [bone])?;
            if c.radius <= Fx::ZERO {
                let problem = "has a collider with a radius that is not above 0";
                return Err(Skel3dError::BadJoint { bone, problem });
            }
            c.radius = at_rest(rest.world_trs(bone).0, c.radius).max(Fx(1));
        }
        self.meet(rig);
        Ok(self)
    }

    /// Lists for each spring the colliders that push it.
    fn meet(&mut self, rig: &SkeletonData3d) {
        self.touches.clear();
        for s in &mut self.springs {
            let from = self.touches.len() as u32;
            let mine = (0u32..)
                .zip(&self.colliders)
                .filter(|(_, c)| c.groups & s.groups != 0 && !hangs_on(rig, c.bone, s.bone));
            self.touches.extend(mine.map(|(i, _)| i));
            s.touches = [from, self.touches.len() as u32];
        }
    }

    pub(crate) fn hash_colliders(&self, h: &mut StateHasher) {
        if !self.colliders.is_empty() {
            // No bone has this number.
            h.write_u32(u32::MAX - 2);
            h.write_u32(self.colliders.len() as u32);
        }
        for c in &self.colliders {
            h.write_u32(u32::from(c.bone.0));
            for v in [c.from, c.to] {
                [v.x, v.y, v.z].into_iter().for_each(|c| h.write_fx(c));
            }
            h.write_fx(c.radius);
            h.write_u32(c.groups);
        }
    }
}
