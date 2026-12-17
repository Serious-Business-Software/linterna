//! A deterministic scene graph with fixed-point transforms, components and prefabs.
#![forbid(unsafe_code)]

pub mod components;
pub mod error;
#[cfg(feature = "skel")]
pub mod follow;
pub mod hash;
pub mod id;
pub mod node;
pub mod prefab;
pub mod scene;
pub mod serde_helpers;
pub mod transform;

pub use components::{Component, ComponentStore, NodeMap};
pub use error::SceneError;
pub use id::NodeId;
pub use node::Node;
pub use prefab::{Prefab, PrefabChild, PrefabIds, PrefabInstance, PrefabNode, PrefabOverride};
pub use scene::{Scene, Walk};
pub use transform::{Position, Transform, WorldTransform, rotate, sin_cos};
