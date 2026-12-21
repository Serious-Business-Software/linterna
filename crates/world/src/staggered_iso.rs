//! Staggered isometric (diamond) tile maps, as Tiled's `"staggered"` orientation stores them.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::{Color, DrawItem, DrawList, SpriteId};
use serde::{Deserialize, Serialize};

use crate::coords::{UNIT, raw_pos, world_pos};
use crate::{DrawError, IsoArt, IsoGrid, Tile, TileCoord, TileMap, TileSheet};

/// Which axis is staggered by half a tile (Tiled's `staggeraxis`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StaggerAxis {
    X,
    Y,
}

/// Which indices along the stagger axis shift by half a tile (Tiled's `staggerindex`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StaggerIndex {
    Odd,
    Even,
}

/// Projection between staggered offset `TileCoord`s and draw space (tile `(0, 0)` has its top
/// corner at the origin and centre at `(0, -half_h)`, matching [`IsoGrid`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StaggeredIsoGrid {
    axis: StaggerAxis,
    index: StaggerIndex,
    iso: IsoGrid,
}

impl StaggeredIsoGrid {
    /// A staggered diamond grid of `tile_w` by `tile_h` draw units. Panics if either is `<= 1` raw unit.
    pub fn new(axis: StaggerAxis, index: StaggerIndex, tile_w: Fx, tile_h: Fx) -> Self {
        Self {
            axis,
            index,
            iso: IsoGrid::new(tile_w, tile_h),
        }
    }

    /// This grid with one elevation step drawn `level` units high.
    pub fn with_level(self, level: Fx) -> Self {
        Self {
            iso: self.iso.with_level(level),
            ..self
        }
    }

    pub fn axis(self) -> StaggerAxis {
        self.axis
    }
    pub fn index(self) -> StaggerIndex {
        self.index
    }
    pub fn iso(self) -> IsoGrid {
        self.iso
    }
    pub fn half_w(self) -> Fx {
        self.iso.half_w()
    }
    pub fn half_h(self) -> Fx {
        self.iso.half_h()
    }
    pub fn level(self) -> Fx {
        self.iso.level()
    }

    /// Converts a staggered tile coordinate to its unstaggered [`IsoGrid`] coordinate (saturating).
    pub fn to_iso(self, at: TileCoord) -> TileCoord {
        let (u, v) = self.to_iso_i64(at);
        coord(i128::from(u), i128::from(v))
    }

    /// Converts an unstaggered [`IsoGrid`] coordinate back to a staggered coordinate (saturating).
    pub fn from_iso(self, iso: TileCoord) -> TileCoord {
        let (x, y) = self.iso_to_staggered(i128::from(iso.x), i128::from(iso.y));
        coord(x, y)
    }

    /// Draw centre of tile `at`'s ground diamond.
    pub fn tile_center(self, at: TileCoord) -> WorldPos {
        self.tile_center_at(at, Fx::ZERO)
    }

    /// Draw centre of tile `at`'s diamond raised `z` elevation steps.
    pub fn tile_center_at(self, at: TileCoord, z: Fx) -> WorldPos {
        world_pos(self.center_raw(at, z).map(clamp_world_raw))
    }

    /// Top, right, bottom and left corners of tile `at`'s ground diamond.
    pub fn corners(self, at: TileCoord) -> [WorldPos; 4] {
        let [cx, cy] = self.center_raw(at, Fx::ZERO);
        let [hw, hh] = [self.half_w(), self.half_h()].map(|v| i128::from(v.raw()));
        [[cx, cy + hh], [cx + hw, cy], [cx, cy - hh], [cx - hw, cy]]
            .map(|p| world_pos(p.map(clamp_world_raw)))
    }

    /// Staggered tile whose ground diamond holds `draw`, or `None` if out of `i32` range.
    pub fn tile_at(self, draw: WorldPos) -> Option<TileCoord> {
        self.tile_at_level(draw, Fx::ZERO)
    }

    /// Staggered tile whose diamond raised `z` elevation steps holds `draw`, matching [`IsoGrid::tile_at_level`].
    pub fn tile_at_level(self, draw: WorldPos, z: Fx) -> Option<TileCoord> {
        let [x, y] = raw_pos(draw).map(i128::from);
        let [hw, hh] = [self.half_w(), self.half_h()].map(|v| i128::from(v.raw()));
        let unit = i128::from(UNIT);
        let (x, y) = (x * unit, y * unit - self.rise(z));
        let den = 2 * hw * hh * unit;
        let (u, v) = (
            (x * hh - y * hw).div_euclid(den),
            (-x * hh - y * hw).div_euclid(den),
        );
        let (col, row) = self.iso_to_staggered(u, v);
        Some(TileCoord {
            x: i32::try_from(col).ok()?,
            y: i32::try_from(row).ok()?,
        })
    }

    /// Four edge-sharing diamond neighbours `[NE, SE, SW, NW]` in [`Self::corners`] edge order (saturating).
    pub fn neighbors(self, at: TileCoord) -> [TileCoord; 4] {
        let (u, v) = self.to_iso_i64(at);
        let (u, v) = (i128::from(u), i128::from(v));
        [(u, v - 1), (u + 1, v), (u, v + 1), (u - 1, v)].map(|(nu, nv)| {
            let (cx, cy) = self.iso_to_staggered(nu, nv);
            coord(cx, cy)
        })
    }

    fn to_iso_i64(self, at: TileCoord) -> (i64, i64) {
        let (x, y) = (i64::from(at.x), i64::from(at.y));
        let (sp, sm) = (|n: i64| (n + (n & 1)) / 2, |n: i64| (n - (n & 1)) / 2);
        match (self.axis, self.index) {
            (StaggerAxis::Y, StaggerIndex::Odd) => (x + sp(y), sm(y) - x),
            (StaggerAxis::Y, StaggerIndex::Even) => (x + sm(y), sp(y) - x),
            (StaggerAxis::X, StaggerIndex::Odd) => (y + sp(x), y - sm(x)),
            (StaggerAxis::X, StaggerIndex::Even) => (y + sm(x), y - sp(x)),
        }
    }

    fn iso_to_staggered(self, u: i128, v: i128) -> (i128, i128) {
        let (sp, sm) = (|n: i128| (n + (n & 1)) / 2, |n: i128| (n - (n & 1)) / 2);
        match (self.axis, self.index) {
            (StaggerAxis::Y, StaggerIndex::Odd) => (u - sp(u + v), u + v),
            (StaggerAxis::Y, StaggerIndex::Even) => (u - sm(u + v), u + v),
            (StaggerAxis::X, StaggerIndex::Odd) => (u - v, u - sp(u - v)),
            (StaggerAxis::X, StaggerIndex::Even) => (u - v, u - sm(u - v)),
        }
    }

    fn center_raw(self, at: TileCoord, z: Fx) -> [i128; 2] {
        let (u, v) = self.to_iso_i64(at);
        let (u, v) = (i128::from(u), i128::from(v));
        let [hw, hh] = [self.half_w(), self.half_h()].map(|v| i128::from(v.raw()));
        let unit = i128::from(UNIT);
        [
            (u - v) * hw,
            (-(u + v + 1) * hh * unit + self.rise(z)).div_euclid(unit),
        ]
    }

    fn rise(self, z: Fx) -> i128 {
        i128::from(z.raw()) * i128::from(self.level().raw())
    }
}

/// Sprite [`draw_staggered_iso_tiles`] draws for staggered tile `at`, bottom on its diamond's bottom.
pub fn staggered_iso_tile_sprite(
    grid: StaggeredIsoGrid,
    at: TileCoord,
    art: IsoArt,
    sprite: SpriteId,
    layer: i8,
) -> DrawItem {
    let half_rise = Fx(art.rise.max(Fx::ZERO).raw() / 2);
    DrawItem::Sprite {
        center: grid
            .tile_center(at)
            .offset(Vec2Fx::new(Fx::ZERO, half_rise)),
        half: Vec2Fx::new(grid.half_w(), grid.half_h().add(half_rise)),
        sprite,
        frame: art.frame,
        flip_x: false,
        tint: Color::White,
        layer,
    }
}

/// Draws staggered isometric tiles in `min..=max` back to front (top to bottom, left to right).
pub fn draw_staggered_iso_tiles(
    map: &TileMap,
    grid: StaggeredIsoGrid,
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
    let mut cells = Vec::new();
    for y in min.y..=max.y {
        for x in min.x..=max.x {
            let at = TileCoord { x, y };
            let (u, v) = grid.to_iso_i64(at);
            cells.push((u + v, u - v, at));
        }
    }
    cells.sort_unstable();
    for (_, _, at) in cells {
        let Some(kind) = art(map.get(at)) else {
            continue;
        };
        let id = sheet.ids.id(at).ok_or(DrawError::UnreservedTiles)?;
        out.push(
            id,
            true,
            staggered_iso_tile_sprite(grid, at, kind, sheet.sprite, sheet.layer),
        );
    }
    Ok(())
}

fn clamp_world_raw(v: i128) -> i64 {
    const CHUNK: i128 = 1i128 << fixed::CHUNK_SHIFT;
    const MIN: i128 = (i32::MIN as i128) * CHUNK;
    const MAX: i128 = (i32::MAX as i128 + 1) * CHUNK - 1;
    v.clamp(MIN, MAX) as i64
}

fn coord(x: i128, y: i128) -> TileCoord {
    let c = |v: i128| v.clamp(i128::from(i32::MIN), i128::from(i32::MAX)) as i32;
    TileCoord { x: c(x), y: c(y) }
}
