//! A deterministic scene graph with fixed-point transforms, components and prefabs.
#![forbid(unsafe_code)]

pub mod error;
pub mod id;
pub mod serde_helpers;

pub use error::SceneError;
pub use id::NodeId;
