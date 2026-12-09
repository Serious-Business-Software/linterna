use fixed::{Fx, Vec2Fx, WorldPos};
use game::{Color, DrawItem, DrawList};

use crate::coords::{raw_pos, world_pos};
use crate::{Tile, TileCoord, TileMap};

/// A contiguous draw ID reservation for a fixed rectangle of tiles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TileDrawIds {
    min: TileCoord,
    size: [u32; 2],
    first_id: u32,
}

impl TileDrawIds {
    pub fn new(min: TileCoord, size: [u32; 2], first_id: u32) -> Option<Self> {
        let [width, height] = size.map(i64::from);
        if width == 0 || height == 0 {
            return None;
        }
        i32::try_from(i64::from(min.x) + width - 1).ok()?;
        i32::try_from(i64::from(min.y) + height - 1).ok()?;
        let last_offset = u64::from(size[0]) * u64::from(size[1]) - 1;
        first_id.checked_add(u32::try_from(last_offset).ok()?)?;
        Some(Self {
            min,
            size,
            first_id,
        })
    }

    pub fn id(&self, coord: TileCoord) -> Option<u32> {
        let x = i64::from(coord.x) - i64::from(self.min.x);
        let y = i64::from(coord.y) - i64::from(self.min.y);
        let [width, height] = self.size.map(i64::from);
        if !(0..width).contains(&x) || !(0..height).contains(&y) {
            return None;
        }
        Some(self.first_id + (y * width + x) as u32)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawError {
    InvalidBounds,
    UnreservedTiles,
}

/// Draws an inclusive tile rectangle in row-major order.
pub fn draw_tiles(
    map: &TileMap,
    min: TileCoord,
    max: TileCoord,
    ids: &TileDrawIds,
    mut color_of: impl FnMut(Tile) -> Option<Color>,
    out: &mut DrawList,
) -> Result<(), DrawError> {
    if min.x > max.x || min.y > max.y {
        return Err(DrawError::InvalidBounds);
    }
    if ids.id(min).is_none() || ids.id(max).is_none() {
        return Err(DrawError::UnreservedTiles);
    }

    let half = Fx(Fx::ONE.raw() / 2);
    for y in min.y..=max.y {
        for x in min.x..=max.x {
            let coord = TileCoord { x, y };
            if let Some(color) = color_of(map.get(coord)) {
                out.push(
                    ids.id(coord).unwrap(),
                    true,
                    DrawItem::Rect {
                        center: coord.center(),
                        half: Vec2Fx::new(half, half),
                        color,
                    },
                );
            }
        }
    }
    Ok(())
}

/// Draws, in row-major order, only the reserved tiles that overlap the world rectangle
/// `view` (its `[min, max]` corners), such as the area a camera shows. Tiles outside the
/// reservation are skipped, so a view past the edge of a level needs no clamping. A view
/// whose minimum is past its maximum on either axis is `InvalidBounds`.
pub fn draw_tiles_in_view(
    map: &TileMap,
    view: [WorldPos; 2],
    ids: &TileDrawIds,
    color_of: impl FnMut(Tile) -> Option<Color>,
    out: &mut DrawList,
) -> Result<(), DrawError> {
    let [low, high] = view.map(raw_pos);
    if (0..2).any(|axis| low[axis] > high[axis]) {
        return Err(DrawError::InvalidBounds);
    }
    // Tile x covers [x, x + 1), so the last tile overlapping the view holds the point just
    // before its maximum.
    let first = TileCoord::from_world_pos_saturating(view[0]);
    let last = TileCoord::from_world_pos_saturating(world_pos(high.map(|v| v - 1)));
    let reserved_max = |min: i32, size: u32| (i64::from(min) + i64::from(size) - 1) as i32;
    let min = TileCoord {
        x: first.x.max(ids.min.x),
        y: first.y.max(ids.min.y),
    };
    let max = TileCoord {
        x: last.x.min(reserved_max(ids.min.x, ids.size[0])),
        y: last.y.min(reserved_max(ids.min.y, ids.size[1])),
    };
    if min.x > max.x || min.y > max.y {
        return Ok(());
    }
    draw_tiles(map, min, max, ids, color_of, out)
}
