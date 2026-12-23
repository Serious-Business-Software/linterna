#![forbid(unsafe_code)]

pub mod accessor;
pub mod extract;
pub mod forward;
pub mod schema;
pub mod validate;
pub mod wire;

pub use accessor::ParsedGlb;
pub use extract::{
    ColliderTag3d, EquipmentSet3d, ExtractedCollider3d, ModelSimData, Socket3d, extract_model_sim,
};
pub use forward::{AuthoredForward, decompose_node_matrix, node_local_trs, resolve_forward};
pub use schema::*;
pub use validate::parse_and_validate_glb;
pub use wire::{
    Asset3dError, CHUNK_BIN, CHUNK_JSON, GLB_MAGIC, GLB_VERSION, RawGlbChunks, parse_glb_chunks,
};
