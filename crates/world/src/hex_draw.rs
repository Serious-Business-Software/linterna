//! Drawing hex maps into a [`DrawList`].

use fixed::{Fx, Vec2Fx};
use game::{Color, DrawItem, DrawList, SpriteId};

use crate::coords::raw_pos;
use crate::{DrawError, Hex, HexGrid, IsoArt, Tile, TileCoord, TileMap, TileSheet};

/// How one hex cell is drawn: a frame of the sheet and how far its art rises above the cell
/// in draw units (zero for flat ground, a tree's or a mountain's height above it).
pub type HexArt = IsoArt;

/// The sprite [`draw_hex_tiles`] draws for `hex`: the cell's width, and its height plus
/// `art.rise`, with its bottom on the cell's bottom edge.
pub fn hex_tile_sprite(
    grid: HexGrid,
    hex: Hex,
    art: HexArt,
    sprite: SpriteId,
    layer: i8,
) -> DrawItem {
    let half_rise = Fx(art.rise.max(Fx::ZERO).raw() / 2);
    DrawItem::Sprite {
        center: grid.center(hex).offset(Vec2Fx::new(Fx::ZERO, half_rise)),
        half: Vec2Fx::new(
            Fx(grid.width().raw() / 2),
            Fx(grid.height().raw() / 2).add(half_rise),
        ),
        sprite,
        frame: art.frame,
        flip_x: false,
        tint: Color::White,
        layer,
    }
}

/// Draws the cells stored in the inclusive column and row rectangle `min..=max` from `sheet`,
/// back to front: from the top of the screen down, and left to right among cells level with
/// each other, so art that rises above its cell overlaps correctly. `art(tile)` says how a cell
/// is drawn (`None` draws nothing). Draw ids come from `sheet.ids` by stored column and row.
pub fn draw_hex_tiles(
    map: &TileMap,
    grid: HexGrid,
    min: TileCoord,
    max: TileCoord,
    sheet: &TileSheet,
    mut art: impl FnMut(Tile) -> Option<HexArt>,
    out: &mut DrawList,
) -> Result<(), DrawError> {
    if min.x > max.x || min.y > max.y {
        return Err(DrawError::InvalidBounds);
    }
    let (Some(_), Some(_)) = (sheet.ids.id(min), sheet.ids.id(max)) else {
        return Err(DrawError::UnreservedTiles);
    };
    let mut cells = Vec::new();
    for y in min.y..=max.y {
        for x in min.x..=max.x {
            let at = TileCoord { x, y };
            let [cx, cy] = raw_pos(grid.tile_center(at));
            cells.push((-cy, cx, at));
        }
    }
    cells.sort_unstable();
    for (_, _, at) in cells {
        let Some(kind) = art(map.get(at)) else {
            continue;
        };
        let id = sheet.ids.id(at).ok_or(DrawError::UnreservedTiles)?;
        let hex = grid.from_offset(at);
        out.push(
            id,
            true,
            hex_tile_sprite(grid, hex, kind, sheet.sprite, sheet.layer),
        );
    }
    Ok(())
}
