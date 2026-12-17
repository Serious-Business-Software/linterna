//! Deterministic 2D skeletal animation (skeletal animation contract, `docs/superpowers/specs/`
//! `2026-12-17-skeletal-animation-contract.md`). Everything that can change play is integer fixed-point.

#![forbid(unsafe_code)]

pub mod anim;
pub mod data;

pub use anim::{Animation, Bezier, BoneChannel, ColorChannel, Curve, DeformKey, Key, Timeline};
pub use data::{
    Attachment, BoneData, EventData, EventValues, IkData, Inherit, Local, MeshVertices,
    SkeletonData, Skin, SlotData, SpriteRef,
};
