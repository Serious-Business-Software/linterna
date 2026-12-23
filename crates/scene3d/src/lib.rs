//! Deterministic float-free 3D scene graph and declarative scene helpers.
#![forbid(unsafe_code)]

pub mod graph;

pub use graph::{Node3d, Node3dId, Scene3d, Scene3dError, Transform3d};
