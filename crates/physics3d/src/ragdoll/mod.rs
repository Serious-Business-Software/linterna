//! Deterministic 3D ragdolls linking [`skel3d`] rigs and [`crate::FixedPhysics3d`] bodies.

mod blend;
mod pose;
mod propose;
mod runtime;

pub use blend::{blend_poses, subtree_bones};
pub use propose::{propose_ragdoll, propose_ragdoll_with};
pub use runtime::{RagdollBodyEntry, RagdollState};

use crate::types::CollisionFilter;
use fixed::{Angle, Fx, QuatFx, Vec3Fx};
use game::StateHasher;
use geom3d::Convex3;
use serde::{Deserialize, Serialize};
use skel3d::{Bone3dId, SkeletonData3d};
use std::collections::BTreeSet;
use std::fmt;

/// Default collision filter for ragdoll limbs: collides with world geometry on all other layers while
/// skipping self-collisions between limbs connected by joints.
pub const RAGDOLL_DEFAULT_FILTER: CollisionFilter = CollisionFilter {
    layers: 1 << 30,
    mask: !(1 << 30),
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RagdollError {
    EmptyBodies,
    UnknownBone { bone: Bone3dId },
    DuplicateBone { bone: Bone3dId },
    InvalidMass { bone: Bone3dId },
    InvalidShape { bone: Bone3dId },
    InvalidJointAxis { bone: Bone3dId },
    BodySpawnFailed { bone: Bone3dId },
    JointSpawnFailed { bone: Bone3dId },
}

impl fmt::Display for RagdollError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::EmptyBodies => f.write_str("ragdoll definition must contain at least one body"),
            Self::UnknownBone { bone } => write!(f, "bone {} is not in the skeleton", bone.0),
            Self::DuplicateBone { bone } => {
                write!(f, "bone {} has more than one ragdoll body", bone.0)
            }
            Self::InvalidMass { bone } => write!(f, "bone {} has non-positive mass", bone.0),
            Self::InvalidShape { bone } => write!(f, "bone {} has an invalid shape", bone.0),
            Self::InvalidJointAxis { bone } => {
                write!(f, "bone {} has a zero-length hinge axis", bone.0)
            }
            Self::BodySpawnFailed { bone } => {
                write!(f, "failed to create collider for bone {}", bone.0)
            }
            Self::JointSpawnFailed { bone } => {
                write!(f, "failed to create joint for bone {}", bone.0)
            }
        }
    }
}

impl std::error::Error for RagdollError {}

/// Collider shape attached to a ragdoll bone body, in the body's own local frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RagdollShape {
    Sphere {
        #[serde(with = "crate::types::serde_fx")]
        radius: Fx,
    },
    Box3 {
        #[serde(with = "game::serde_vec3")]
        half_extents: Vec3Fx,
    },
    Capsule {
        #[serde(with = "crate::types::serde_fx")]
        half_height: Fx,
        #[serde(with = "crate::types::serde_fx")]
        radius: Fx,
    },
}

impl RagdollShape {
    pub fn to_convex(self) -> Convex3 {
        match self {
            Self::Sphere { radius } => Convex3::Sphere { radius },
            Self::Box3 { half_extents } => Convex3::Box3 { half_extents },
            Self::Capsule {
                half_height,
                radius,
            } => Convex3::CapsuleY {
                half_height,
                radius,
            },
        }
    }

    pub fn is_valid(self) -> bool {
        match self {
            Self::Sphere { radius } => radius > Fx::ZERO,
            Self::Box3 { half_extents: h } => h.x > Fx::ZERO && h.y > Fx::ZERO && h.z > Fx::ZERO,
            Self::Capsule {
                half_height,
                radius,
            } => half_height >= Fx::ZERO && radius > Fx::ZERO,
        }
    }

    pub fn hash_into(self, h: &mut StateHasher) {
        match self {
            Self::Sphere { radius } => {
                h.write_u32(0);
                h.write_fx(radius);
            }
            Self::Box3 { half_extents } => {
                h.write_u32(1);
                write_vec3(h, half_extents);
            }
            Self::Capsule {
                half_height,
                radius,
            } => {
                h.write_u32(2);
                h.write_fx(half_height);
                h.write_fx(radius);
            }
        }
    }
}

/// Joint connecting a child ragdoll body to its nearest bodied ancestor bone.
///
/// `physics3d` ball joints currently have no swing limits, so limited hinges are recommended for
/// limbs meanwhile.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RagdollJoint {
    /// Hinge turning about `axis` (in the child bone's local space) with optional angular limits
    /// counted from the skeleton's rest pose.
    Hinge {
        #[serde(with = "game::serde_vec3")]
        axis: Vec3Fx,
        #[serde(with = "crate::serde_state::opt_angle2_serde")]
        limits: Option<[Angle; 2]>,
    },
    Ball,
    Fixed,
}

impl RagdollJoint {
    pub fn is_valid(self) -> bool {
        match self {
            Self::Hinge { axis, .. } => axis.normalize_or_zero() != Vec3Fx::ZERO,
            Self::Ball | Self::Fixed => true,
        }
    }

    pub fn hash_into(self, h: &mut StateHasher) {
        match self {
            Self::Hinge { axis, limits } => {
                h.write_u32(0);
                write_vec3(h, axis);
                h.write_u32(u32::from(limits.is_some()));
                if let Some([lo, hi]) = limits {
                    h.write_u32(lo.0);
                    h.write_u32(hi.0);
                }
            }
            Self::Ball => h.write_u32(1),
            Self::Fixed => h.write_u32(2),
        }
    }
}

/// Plain data describing one rigid body attached to a bone of a skeleton.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RagdollBodyDef {
    pub bone: Bone3dId,
    pub shape: RagdollShape,
    #[serde(with = "crate::types::serde_fx")]
    pub mass: Fx,
    /// Offset from the bone's origin to the body center, in the bone's local space.
    #[serde(with = "game::serde_vec3")]
    pub local_offset: Vec3Fx,
    /// Rotation from the bone's local frame to the body's local frame.
    #[serde(with = "game::serde_quat")]
    pub local_rot: QuatFx,
    /// Joint to the nearest bodied ancestor bone, or `None` for the root body.
    pub joint: Option<RagdollJoint>,
    #[serde(with = "crate::types::serde_fx")]
    pub friction: Fx,
    #[serde(with = "crate::types::serde_fx")]
    pub restitution: Fx,
}

/// Plain data describing a full ragdoll setup for a [`SkeletonData3d`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RagdollDef {
    pub bodies: Vec<RagdollBodyDef>,
    pub filter: CollisionFilter,
    pub can_sleep: bool,
    pub ccd: bool,
}

impl RagdollDef {
    pub fn validate(&self, rig: &SkeletonData3d) -> Result<(), RagdollError> {
        if self.bodies.is_empty() {
            return Err(RagdollError::EmptyBodies);
        }
        let bone_count = rig.bones().len();
        let mut seen = BTreeSet::new();
        for body in &self.bodies {
            if usize::from(body.bone.0) >= bone_count {
                return Err(RagdollError::UnknownBone { bone: body.bone });
            }
            if !seen.insert(body.bone) {
                return Err(RagdollError::DuplicateBone { bone: body.bone });
            }
            if body.mass <= Fx::ZERO {
                return Err(RagdollError::InvalidMass { bone: body.bone });
            }
            if !body.shape.is_valid() {
                return Err(RagdollError::InvalidShape { bone: body.bone });
            }
            if let Some(joint) = body.joint
                && !joint.is_valid()
            {
                return Err(RagdollError::InvalidJointAxis { bone: body.bone });
            }
        }
        Ok(())
    }

    pub fn body_index(&self, bone: Bone3dId) -> Option<usize> {
        self.bodies.iter().position(|b| b.bone == bone)
    }

    /// Nearest ancestor bone of `bodies[body_index]` that also has a body in this definition.
    pub fn parent_body_index(&self, rig: &SkeletonData3d, body_index: usize) -> Option<usize> {
        let bone = self.bodies.get(body_index)?.bone;
        let mut cur = rig.bones().get(usize::from(bone.0))?.parent;
        while let Some(parent_bone) = cur {
            if let Some(idx) = self.body_index(parent_bone) {
                return Some(idx);
            }
            cur = rig.bones().get(usize::from(parent_bone.0))?.parent;
        }
        None
    }

    pub fn hash_into(&self, h: &mut StateHasher) {
        h.write_u32(self.bodies.len() as u32);
        h.write_u32(self.filter.layers);
        h.write_u32(self.filter.mask);
        h.write_u32(u32::from(self.can_sleep) | (u32::from(self.ccd) << 1));
        for body in &self.bodies {
            h.write_u32(u32::from(body.bone.0));
            body.shape.hash_into(h);
            h.write_fx(body.mass);
            write_vec3(h, body.local_offset);
            for c in body.local_rot.components_q30() {
                h.write_i32(c);
            }
            h.write_u32(u32::from(body.joint.is_some()));
            if let Some(joint) = body.joint {
                joint.hash_into(h);
            }
            h.write_fx(body.friction);
            h.write_fx(body.restitution);
        }
    }
}

pub(crate) fn write_vec3(h: &mut StateHasher, v: Vec3Fx) {
    h.write_fx(v.x);
    h.write_fx(v.y);
    h.write_fx(v.z);
}
