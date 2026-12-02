//! Deterministic tile worlds for games.
#![forbid(unsafe_code)]

mod coords;
mod draw;
mod geometry;
mod state;
mod tiles;

pub use coords::{CHUNK_SIZE, ChunkCoord, TileCoord};
pub use draw::{DrawError, TileDrawIds, draw_tiles};
pub use geometry::{MAX_BOX_EXTENT, QueryError, WorldAabb, overlaps_solid};
pub use state::{ChunkChange, DiffError, TileMapDiff};
pub use tiles::{Chunk, ChunkGenerator, Tile, TileMap};
