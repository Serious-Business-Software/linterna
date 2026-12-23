#![forbid(unsafe_code)]

pub mod accessor;
pub mod schema;
pub mod wire;

pub use accessor::ParsedGlb;
pub use schema::*;
pub use wire::{
    Asset3dError, CHUNK_BIN, CHUNK_JSON, GLB_MAGIC, GLB_VERSION, RawGlbChunks, parse_glb_chunks,
};
