//! Tile maps drawn from a sprite sheet, with each tile's frame picked from its neighbours (autotiling).

use fixed::{Fx, Vec2Fx};
use game::{Color, DrawItem, DrawList, SpriteId};

use crate::{DrawError, Tile, TileCoord, TileDrawIds, TileMap, blob_index, blob_mask, edge_mask};

/// Which frame of the sheet a tile draws. Neighbour directions are as drawn on screen: up is `y + 1`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileArt {
    /// Always this frame.
    Frame(u16),
    /// Sixteen frames from `first`, picked by which of the four neighbours connect: add 1 for the one above, 2 to
    /// the right, 4 below and 8 to the left.
    Edge(u16),
    /// Forty-seven frames from `first`, picked by the eight neighbours reduced to the standard blob cases (see
    /// [`blob_index`]), counting from the one above clockwise.
    Blob(u16),
}

/// The sheet a tile map draws from, the layer it draws on and the draw ids it uses.
#[derive(Clone, Copy, Debug)]
pub struct TileSheet {
    pub sprite: SpriteId,
    pub layer: i8,
    pub ids: TileDrawIds,
}

const AROUND: [[i32; 2]; 8] = [
    [0, 1],
    [1, 1],
    [1, 0],
    [1, -1],
    [0, -1],
    [-1, -1],
    [-1, 0],
    [-1, 1],
];

/// The frame `art` picks for the tile at `at`, where `connects(neighbour)` says whether a neighbouring cell joins it.
pub fn tile_frame(art: TileArt, at: TileCoord, mut connects: impl FnMut(TileCoord) -> bool) -> u16 {
    let mut same = |[dx, dy]: [i32; 2]| {
        connects(TileCoord {
            x: at.x.saturating_add(dx),
            y: at.y.saturating_add(dy),
        })
    };
    match art {
        TileArt::Frame(frame) => frame,
        TileArt::Edge(first) => {
            let mask = edge_mask([0, 2, 4, 6].map(|i| same(AROUND[i])));
            first.saturating_add(u16::from(mask))
        }
        TileArt::Blob(first) => {
            let mask = blob_mask(AROUND.map(&mut same));
            first.saturating_add(u16::from(blob_index(mask)))
        }
    }
}

/// Draws the cells of the inclusive rectangle `min..=max` from `sheet`, row by row: `art(cell)` says how a cell is
/// drawn (`None` draws nothing) and `connects(cell, neighbour)` whether a neighbour joins it for autotiling. Each
/// sprite fills its one-unit cell, centred on [`TileCoord::center`], with the draw id `sheet.ids` gives the cell.
/// This works for any grid; [`draw_tile_sprites`] reads the cells from a [`TileMap`].
pub fn draw_cell_sprites(
    min: TileCoord,
    max: TileCoord,
    sheet: &TileSheet,
    mut art: impl FnMut(TileCoord) -> Option<TileArt>,
    mut connects: impl FnMut(TileCoord, TileCoord) -> bool,
    out: &mut DrawList,
) -> Result<(), DrawError> {
    if min.x > max.x || min.y > max.y {
        return Err(DrawError::InvalidBounds);
    }
    let (Some(_), Some(_)) = (sheet.ids.id(min), sheet.ids.id(max)) else {
        return Err(DrawError::UnreservedTiles);
    };
    let half = Fx(Fx::ONE.raw() / 2);
    for y in min.y..=max.y {
        for x in min.x..=max.x {
            let at = TileCoord { x, y };
            let Some(kind) = art(at) else {
                continue;
            };
            let frame = tile_frame(kind, at, |n| connects(at, n));
            let id = sheet.ids.id(at).ok_or(DrawError::UnreservedTiles)?;
            let item = DrawItem::Sprite {
                center: at.center(),
                half: Vec2Fx::new(half, half),
                sprite: sheet.sprite,
                frame,
                flip_x: false,
                tint: Color::White,
                layer: sheet.layer,
            };
            out.push(id, true, item);
        }
    }
    Ok(())
}

/// [`draw_cell_sprites`] over a [`TileMap`]: `art(tile)` says how a tile is drawn and `connects(tile, neighbour)`
/// whether a neighbouring tile joins it.
pub fn draw_tile_sprites(
    map: &TileMap,
    min: TileCoord,
    max: TileCoord,
    sheet: &TileSheet,
    mut art: impl FnMut(Tile) -> Option<TileArt>,
    mut connects: impl FnMut(Tile, Tile) -> bool,
    out: &mut DrawList,
) -> Result<(), DrawError> {
    draw_cell_sprites(
        min,
        max,
        sheet,
        |at| art(map.get(at)),
        |at, n| connects(map.get(at), map.get(n)),
        out,
    )
}
