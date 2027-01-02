//! Deterministic float-free 3D scene graph and declarative scene helpers.
#![forbid(unsafe_code)]

mod blob;
pub mod blockout;
pub mod emit;
pub mod format;
pub mod graph;
mod load;

pub use blockout::BlockoutBuilder;
pub use format::{
    BlobPartDoc, ColliderKindDoc, DecimalFx, LightKindDoc, MaterialDoc, NodeMeta, NodePayload,
    PrimitiveKind, Scene3dDoc, SceneNodeDoc,
};
pub use graph::{BoundModel3d, Node3d, Node3dId, Scene3d, Scene3dError, Transform3d};
