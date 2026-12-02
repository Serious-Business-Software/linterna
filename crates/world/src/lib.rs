//! Deterministic tile worlds for games.
#![forbid(unsafe_code)]

mod coords;
mod tiles;

pub use coords::{CHUNK_SIZE, ChunkCoord, TileCoord};
pub use tiles::{Chunk, ChunkGenerator, Tile, TileMap};
