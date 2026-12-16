//! Merges solid tile boundaries into minimal world-space occluder edge runs.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::{DrawItem, DrawList, OccluderShape};

use crate::coords::{UNIT, world_pos};
use crate::{DrawError, Tile, TileCoord, TileMap};

/// Maximum tile span along either axis whose edge offsets fit in `Fx` without overflowing.
const MAX_OCCLUDER_SPAN: i64 = (i32::MAX / Fx::ONE.raw()) as i64;
/// The most tiles one call scans (a 1024 by 1024 region). Pass the tiles around the camera, not a whole world.
pub const MAX_OCCLUDER_TILES: i64 = 1 << 20;

/// Turns the exterior faces of solid tiles in `min..=max` into merged horizontal and vertical
/// segments relative to the returned `origin` (the bottom-left corner of `min`). Shared faces
/// between adjacent solid tiles are omitted, so a 20-tile straight wall becomes 4 edges rather
/// than 80.
pub fn tile_occluder_segments(
    map: &TileMap,
    min: TileCoord,
    max: TileCoord,
) -> Result<(WorldPos, Vec<[Vec2Fx; 2]>), DrawError> {
    tile_occluder_segments_where(map, min, max, |t| t.solid)
}

/// Like [`tile_occluder_segments`], using `blocks` to decide which tiles block light (for example
/// `|t| t.opaque`).
pub fn tile_occluder_segments_where(
    map: &TileMap,
    min: TileCoord,
    max: TileCoord,
    mut blocks: impl FnMut(Tile) -> bool,
) -> Result<(WorldPos, Vec<[Vec2Fx; 2]>), DrawError> {
    if min.x > max.x || min.y > max.y {
        return Err(DrawError::InvalidBounds);
    }
    let width = i64::from(max.x) - i64::from(min.x) + 1;
    let height = i64::from(max.y) - i64::from(min.y) + 1;
    if width > MAX_OCCLUDER_SPAN
        || height > MAX_OCCLUDER_SPAN
        || width * height > MAX_OCCLUDER_TILES
    {
        return Err(DrawError::InvalidBounds);
    }

    let origin = world_pos([i64::from(min.x) * UNIT, i64::from(min.y) * UNIT]);
    let w = width as usize;
    let h = height as usize;
    // Grid with a 1-tile halo on every side so neighbor checks stay O(1) and check real adjacent tiles.
    let stride = w + 2;
    let mut grid = vec![false; stride * (h + 2)];
    for gy in 0..=(h + 1) {
        let Ok(ty) = i32::try_from(i64::from(min.y) + gy as i64 - 1) else {
            continue;
        };
        for gx in 0..=(w + 1) {
            let Ok(tx) = i32::try_from(i64::from(min.x) + gx as i64 - 1) else {
                continue;
            };
            grid[gy * stride + gx] = blocks(map.get(TileCoord { x: tx, y: ty }));
        }
    }
    let at = |gx: usize, gy: usize| grid[gy * stride + gx];
    let pt = |dx: usize, dy: usize| Vec2Fx::new(Fx::from_int(dx as i32), Fx::from_int(dy as i32));

    let mut segments = Vec::new();

    // Horizontal runs: bottom face (dy = row) and top face (dy = row + 1) of each row.
    for row in 0..h {
        let gy = row + 1;
        for (neighbor_gy, dy) in [(gy - 1, row), (gy + 1, row + 1)] {
            let mut col = 0;
            while col < w {
                if at(col + 1, gy) && !at(col + 1, neighbor_gy) {
                    let start = col;
                    while col < w && at(col + 1, gy) && !at(col + 1, neighbor_gy) {
                        col += 1;
                    }
                    segments.push([pt(start, dy), pt(col, dy)]);
                } else {
                    col += 1;
                }
            }
        }
    }

    // Vertical runs: left face (dx = col) and right face (dx = col + 1) of each column.
    for col in 0..w {
        let gx = col + 1;
        for (neighbor_gx, dx) in [(gx - 1, col), (gx + 1, col + 1)] {
            let mut row = 0;
            while row < h {
                if at(gx, row + 1) && !at(neighbor_gx, row + 1) {
                    let start = row;
                    while row < h && at(gx, row + 1) && !at(neighbor_gx, row + 1) {
                        row += 1;
                    }
                    segments.push([pt(dx, start), pt(dx, row)]);
                } else {
                    row += 1;
                }
            }
        }
    }

    Ok((origin, segments))
}

/// Pushes one [`DrawItem::Occluder`] containing the merged solid tile edges in `min..=max` onto
/// `out` with draw id `id`. Emits nothing when no solid tiles fall inside `min..=max`.
pub fn draw_tile_occluders(
    map: &TileMap,
    min: TileCoord,
    max: TileCoord,
    id: u32,
    out: &mut DrawList,
) -> Result<(), DrawError> {
    draw_tile_occluders_where(map, min, max, id, |t| t.solid, out)
}

/// Like [`draw_tile_occluders`], using `blocks` to decide which tiles block light.
pub fn draw_tile_occluders_where(
    map: &TileMap,
    min: TileCoord,
    max: TileCoord,
    id: u32,
    blocks: impl FnMut(Tile) -> bool,
    out: &mut DrawList,
) -> Result<(), DrawError> {
    let (origin, segments) = tile_occluder_segments_where(map, min, max, blocks)?;
    if !segments.is_empty() {
        out.push(
            id,
            true,
            DrawItem::Occluder {
                origin,
                shape: OccluderShape::Segments(segments),
            },
        );
    }
    Ok(())
}
