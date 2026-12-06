//! A deterministic scene graph with fixed-point transforms, components and prefabs.
#![forbid(unsafe_code)]

pub mod error;
pub mod id;
pub mod node;
pub mod scene;
pub mod serde_helpers;
pub mod transform;

pub use error::SceneError;
pub use id::NodeId;
pub use node::Node;
pub use scene::{Scene, Walk};
pub use transform::{Position, Transform, WorldTransform, rotate, sin_cos};
