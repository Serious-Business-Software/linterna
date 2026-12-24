#![forbid(unsafe_code)]

pub mod backend;
pub mod conformance;
pub mod narrowphase;
pub mod queries;
mod serde_state;
pub mod sleep;
pub mod solver;
pub mod types;
pub mod world;

pub use backend::Physics3dBackend;
pub use types::*;
pub use world::{ContactPoint3, FixedPhysics3d, Manifold3};
