#![forbid(unsafe_code)]

pub mod backend;
pub mod ccd;
pub mod character;
pub mod conformance;
mod field;
mod field_cast;
mod field_contacts;
mod field_sets;
pub mod joints;
pub mod narrowphase;
pub mod queries;
mod query_index;
pub mod ragdoll;
mod serde_state;
pub mod sleep;
pub mod solver;
pub mod spatial;
pub mod types;
pub mod world;

pub use backend::Physics3dBackend;
pub use character::{Character3dConfig, Character3dState, move_character_3d};
pub use field::FieldEdited3d;
pub use skel3d;
pub use types::*;
pub use world::{ContactPoint3, FixedPhysics3d, Manifold3};
