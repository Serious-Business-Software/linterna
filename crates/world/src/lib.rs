//! Deterministic tile worlds for games.
#![forbid(unsafe_code)]

mod coords;
mod draw;
mod state;
mod tiles;

pub use coords::{CHUNK_SIZE, ChunkCoord, TileCoord};
pub use draw::{DrawError, TileDrawIds, draw_tiles};
pub use state::{ChunkChange, DiffError, TileMapDiff};
pub use tiles::{Chunk, ChunkGenerator, Tile, TileMap};
