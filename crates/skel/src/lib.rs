//! Deterministic 2D skeletal animation (skeletal animation contract, `docs/superpowers/specs/`
//! `2026-12-17-skeletal-animation-contract.md`). Everything that can change play is integer fixed-point.

#![forbid(unsafe_code)]

pub mod anim;
pub mod blend;
pub mod conformance;
pub mod curve;
pub mod data;
mod draw;
pub mod error;
pub mod events;
pub mod format;
pub mod geometry;
mod hash;
pub mod ids;
mod ik;
pub mod pose;
pub mod query;
pub mod registry;
pub mod serde_parts;
// The plan's `serde.rs`, named `serialized` because a module named `serde` would shadow the crate.
mod serialized;
pub mod setup;
pub mod skeleton;
mod skin;
pub mod state;
pub mod timeline;
pub mod validate;
mod validate_anim;

pub use anim::{Animation, Bezier, BoneChannel, ColorChannel, Curve, DeformKey, Key, Timeline};
pub use data::{
    Attachment, BoneData, EventData, EventValues, IkData, Inherit, Local, MeshVertices,
    SkeletonData, Skin, SlotData, SpriteRef,
};
pub use error::SkelError;
pub use geometry::{Geometry, GeometryItem};
pub use ids::{AnimId, BoneId, EventId, Id, IkId, SkinId, SlotId};
pub use pose::Pose;
pub use registry::{lookup, register};
pub use setup::compose;
pub use skeleton::{FiredEvent, Skeleton, SkeletonId};
pub use state::{AnimState, Blend, Entry, TrackPlay};
pub use timeline::{Channels, Deform, IkPose, SlotPose};
