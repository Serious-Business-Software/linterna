//! Drawing isometric maps and the things on them into a [`DrawList`].

use fixed::{Fx, Vec2Fx, WorldPos};
use game::{Color, DrawItem, DrawList, SpriteId};

use crate::{DrawError, IsoBox, IsoGrid, Tile, TileCoord, TileMap, TileSheet, iso_depth_order};

/// How one iso tile is drawn: a frame of the sheet, and how far its art rises above its
/// diamond in draw units (zero for a flat floor tile, a wall's height for a wall).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IsoArt {
    pub frame: u16,
    pub rise: Fx,
}

impl IsoArt {
    /// A flat tile drawn with `frame`.
    pub const fn flat(frame: u16) -> Self {
        Self {
            frame,
            rise: Fx::ZERO,
        }
    }
}

/// One item for [`push_iso_sorted`]: the space it takes, its draw id, whether it snaps (see
/// [`DrawList::push`]) and what it draws.
#[derive(Clone, Debug, PartialEq)]
pub struct IsoDraw {
    pub space: IsoBox,
    pub id: u32,
    pub snap: bool,
    pub item: DrawItem,
}

impl IsoGrid {
    /// The centre of a sprite `half_h` units half-high whose bottom stands at the sim point
    /// `feet`, raised `z` elevation steps.
    pub fn standing_center(self, feet: WorldPos, z: Fx, half_h: Fx) -> WorldPos {
        self.to_draw_at(feet, z)
            .offset(Vec2Fx::new(Fx::ZERO, half_h))
    }
}

/// The sprite [`draw_iso_tiles`] draws for tile `at`: the diamond's width, and its height plus
/// `art.rise`, with its bottom on the diamond's bottom corner.
pub fn iso_tile_sprite(
    grid: IsoGrid,
    at: TileCoord,
    art: IsoArt,
    sprite: SpriteId,
    layer: i8,
) -> DrawItem {
    let rise = art.rise.max(Fx::ZERO);
    let half_rise = Fx(rise.raw() / 2);
    let center = grid
        .tile_center(at)
        .offset(Vec2Fx::new(Fx::ZERO, half_rise));
    DrawItem::Sprite {
        center,
        half: Vec2Fx::new(grid.half_w(), grid.half_h().add(half_rise)),
        sprite,
        frame: art.frame,
        flip_x: false,
        tint: Color::White,
        layer,
    }
}

/// Draws the tiles of the inclusive rectangle `min..=max` from `sheet`, back to front: rows of
/// equal `x + y` from the top of the map down, each from left to right. `art(tile)` says how a
/// tile is drawn (`None` draws nothing). Tall tiles drawn this way overlap each other correctly;
/// to draw units among them, give both to [`push_iso_sorted`] instead and draw only the floor
/// here, on a lower layer.
pub fn draw_iso_tiles(
    map: &TileMap,
    grid: IsoGrid,
    min: TileCoord,
    max: TileCoord,
    sheet: &TileSheet,
    mut art: impl FnMut(Tile) -> Option<IsoArt>,
    out: &mut DrawList,
) -> Result<(), DrawError> {
    if min.x > max.x || min.y > max.y {
        return Err(DrawError::InvalidBounds);
    }
    let (Some(_), Some(_)) = (sheet.ids.id(min), sheet.ids.id(max)) else {
        return Err(DrawError::UnreservedTiles);
    };
    let [x0, y0, x1, y1] = [min.x, min.y, max.x, max.y].map(i64::from);
    for sum in x0 + y0..=x1 + y1 {
        for x in x0.max(sum - y1)..=x1.min(sum - y0) {
            let at = TileCoord {
                x: x as i32,
                y: (sum - x) as i32,
            };
            let Some(kind) = art(map.get(at)) else {
                continue;
            };
            let id = sheet.ids.id(at).ok_or(DrawError::UnreservedTiles)?;
            out.push(
                id,
                true,
                iso_tile_sprite(grid, at, kind, sheet.sprite, sheet.layer),
            );
        }
    }
    Ok(())
}

/// Pushes `items` to `out` back to front, in [`iso_depth_order`] of their spaces.
pub fn push_iso_sorted(grid: IsoGrid, items: Vec<IsoDraw>, out: &mut DrawList) {
    let spaces: Vec<IsoBox> = items.iter().map(|item| item.space).collect();
    let order = iso_depth_order(grid, &spaces);
    let mut items: Vec<Option<IsoDraw>> = items.into_iter().map(Some).collect();
    for i in order {
        if let Some(draw) = items[i].take() {
            out.push(draw.id, draw.snap, draw.item);
        }
    }
}
