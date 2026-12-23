#![forbid(unsafe_code)]

pub mod schema;
pub mod wire;

pub use schema::*;
pub use wire::{
    Asset3dError, CHUNK_BIN, CHUNK_JSON, GLB_MAGIC, GLB_VERSION, RawGlbChunks, parse_glb_chunks,
};
