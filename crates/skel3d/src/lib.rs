#![forbid(unsafe_code)]

pub mod anim;
pub mod data;
pub mod ik;
mod ik_within;
pub mod instance;
pub mod limits;
mod oval;
mod q30;
mod rules;
pub mod springs;
mod straight;
pub mod timeline;

pub use anim::{AnimState3d, FiredEvent3d, LayerBlend3d, Pose3dEval};
pub use data::{Bone3dId, BoneData3d, Clip3dId, MAX_BONES_3D, Skel3dError, SkeletonData3d};
pub use ik::{LookAtIk3d, TwoBoneIk3d};
pub use instance::{Skeleton3d, select_top_8_morphs};
pub use limits::{JointLimit3d, JointLimits3d};
pub use springs::{SpringBone3d, SpringRig3d, SpringState3d};
pub use timeline::{
    BoneTrs3d, ClipData3d, Event3dId, EventKey3d, Interp3d, Tangents3d, Track3d, TrackValues3d,
};
