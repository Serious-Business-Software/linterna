//! Deterministic tile worlds for games.
#![forbid(unsafe_code)]

mod autotile;
mod boundary;
mod coords;
mod distance;
mod draw;
mod geometry;
mod hex;
mod hex_draw;
mod hex_path;
mod hex_project;
mod hex_sight;
#[cfg(feature = "import")]
pub mod import;
mod iso;
mod iso_draw;
mod iso_sort;
mod noise;
mod occluders;
mod path;
mod ray;
mod regions;
#[cfg(feature = "import")]
pub mod rooms;
#[cfg(feature = "import")]
mod serde_fx;
mod shape_cut;
mod shape_draw;
mod shape_index;
mod shape_layer;
pub mod shapes;
mod staggered_iso;
mod state;
pub mod stream;
mod sweep;
mod tile_base;
mod tile_sprites;
mod tiles;
mod vault;
mod visibility;

pub use autotile::{
    AutoTileMask, AutoTileRules, AutotileLayer, BLOB_MASKS, TerrainId, TerrainRule, blob_index,
    blob_mask, edge_mask, reduce_blob, wang_mask,
};
pub use coords::{CHUNK_SIZE, ChunkCoord, TileCoord};
pub use distance::{
    DistanceField, DistanceFieldCache, DistanceScratch, FIELD_RETENTION_TICKS, MAX_CACHED_FIELDS,
    TileRect, distance_field, distance_field_with,
};
pub use draw::{DrawError, TileDrawIds, draw_tiles, draw_tiles_in_view};
pub use geometry::{MAX_BOX_EXTENT, QueryError, WorldAabb, overlaps_solid};
pub use hex::{Hex, HexGrid, HexOffset, HexOrientation};
pub use hex_draw::{HexArt, draw_hex_tiles, hex_tile_sprite};
pub use hex_path::{HexRange, find_hex_path, hex_move_range};
pub use hex_sight::{hex_line_of_sight, hex_visible};
pub use iso::IsoGrid;
pub use iso_draw::{IsoArt, IsoDraw, draw_iso_tiles, iso_tile_sprite, push_iso_sorted};
pub use iso_sort::{IsoBox, iso_depth_order};
pub use noise::{NoiseEvent, NoiseField, noise_field};
pub use occluders::{
    draw_tile_occluders, draw_tile_occluders_where, tile_occluder_segments,
    tile_occluder_segments_where,
};
pub use path::{
    PathError, PathFollower, PathLimits, PathMoves, PathStep, find_path, find_path_with,
};
pub use ray::{MAX_RAY_DELTA, RayHit, ViewCone, in_view_cone, line_of_sight, raycast};
pub use regions::{MAX_REGION_CELLS, StepField};
pub use staggered_iso::{
    StaggerAxis, StaggerIndex, StaggeredIsoGrid, draw_staggered_iso_tiles,
    staggered_iso_tile_sprite,
};
pub use state::{ChunkChange, DiffError, TileMapDiff};
pub use sweep::{BoxMove, MAX_SWEEP_DELTA, SweepResult, move_box, sweep_aabb};
pub use tile_base::{MAX_BASE_CHUNKS, TileBase, TileMapDiffV2};
pub use tile_sprites::{TileArt, TileSheet, draw_cell_sprites, draw_tile_sprites, tile_frame};
pub use tiles::{Chunk, ChunkGenerator, DEFAULT_CHUNK_CACHE, Tile, TileMap};
pub use visibility::{VisibilitySet, visible_tiles};
