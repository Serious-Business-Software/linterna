//! Isometric (diamond, 2:1) maps. An iso map is the square tile grid drawn as diamonds, so it
//! stores its tiles in a [`TileMap`](crate::TileMap) and every square-grid query works on it in
//! sim space; this module converts between sim space and draw space.

use fixed::{Fx, WorldPos};

use crate::TileCoord;
use crate::coords::{UNIT, raw_pos, world_pos};

/// How a square tile map is drawn as diamonds. The sim point `(u, v)` (in tiles, as
/// [`TileCoord::center`] gives) at elevation `z` draws at `x = (u - v) * half_w` and
/// `y = -(u + v) * half_h + z * level`: tile `(0, 0)` is at the top, `x` runs down to the
/// right and `y` down to the left, as in Tiled. All conversions are integer math.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IsoGrid {
    half_w: Fx,
    half_h: Fx,
    level: Fx,
}

impl IsoGrid {
    /// A grid whose diamonds are `tile_w` wide and `tile_h` tall in draw units (2:1 is
    /// `tile_w = 2 * tile_h`). One elevation step raises a point by `tile_h`.
    ///
    /// # Panics
    ///
    /// When either size is not above one raw unit.
    pub fn new(tile_w: Fx, tile_h: Fx) -> Self {
        assert!(
            tile_w.raw() > 1 && tile_h.raw() > 1,
            "an iso tile needs a width and height above one raw unit, got {tile_w:?} by {tile_h:?}"
        );
        Self {
            half_w: Fx(tile_w.raw() / 2),
            half_h: Fx(tile_h.raw() / 2),
            level: tile_h,
        }
    }

    /// This grid with one elevation step drawn `level` units high.
    pub fn with_level(self, level: Fx) -> Self {
        Self { level, ..self }
    }

    pub fn half_w(self) -> Fx {
        self.half_w
    }

    pub fn half_h(self) -> Fx {
        self.half_h
    }

    pub fn level(self) -> Fx {
        self.level
    }

    /// Where the sim point `sim` on the ground draws.
    pub fn to_draw(self, sim: WorldPos) -> WorldPos {
        self.to_draw_at(sim, Fx::ZERO)
    }

    /// Where the sim point `sim` raised `z` elevation steps draws.
    pub fn to_draw_at(self, sim: WorldPos, z: Fx) -> WorldPos {
        let [u, v] = raw_pos(sim).map(i128::from);
        let unit = i128::from(UNIT);
        let x = ((u - v) * i128::from(self.half_w.raw())).div_euclid(unit);
        let y = (-(u + v) * i128::from(self.half_h.raw()) + self.rise(z)).div_euclid(unit);
        world_pos([x, y].map(clamp_i64))
    }

    /// The sim point on the ground that draws at `draw`, rounded down to the raw unit.
    pub fn from_draw(self, draw: WorldPos) -> WorldPos {
        let [x, y] = raw_pos(draw).map(i128::from);
        let (hw, hh) = (i128::from(self.half_w.raw()), i128::from(self.half_h.raw()));
        let unit = i128::from(UNIT);
        let den = 2 * hw * hh;
        let u = (x * hh - y * hw) * unit;
        let v = (-x * hh - y * hw) * unit;
        world_pos([u, v].map(|n| clamp_i64(n.div_euclid(den))))
    }

    /// The tile whose ground diamond holds the draw point `draw`, as for a pointer. `None`
    /// when the tile's coordinates do not fit in `i32`.
    pub fn tile_at(self, draw: WorldPos) -> Option<TileCoord> {
        self.tile_at_level(draw, Fx::ZERO)
    }

    /// The tile whose diamond raised `z` elevation steps holds `draw`, for picking the top of
    /// a raised floor. Exact: a point on an edge belongs to the tile nearer the bottom of the screen.
    pub fn tile_at_level(self, draw: WorldPos, z: Fx) -> Option<TileCoord> {
        let [x, y] = raw_pos(draw).map(i128::from);
        let (hw, hh) = (i128::from(self.half_w.raw()), i128::from(self.half_h.raw()));
        let unit = i128::from(UNIT);
        // Scale by `unit` so the elevation's raw product stays exact.
        let (x, y) = (x * unit, y * unit - self.rise(z));
        let den = 2 * hw * hh * unit;
        let u = (x * hh - y * hw).div_euclid(den);
        let v = (-x * hh - y * hw).div_euclid(den);
        Some(TileCoord {
            x: i32::try_from(u).ok()?,
            y: i32::try_from(v).ok()?,
        })
    }

    /// The draw position of the centre of tile `at`'s ground diamond.
    pub fn tile_center(self, at: TileCoord) -> WorldPos {
        self.to_draw(at.center())
    }

    /// The top, right, bottom and left corners of tile `at`'s ground diamond.
    pub fn corners(self, at: TileCoord) -> [WorldPos; 4] {
        let corner = |dx: i64, dy: i64| {
            let sim = [i64::from(at.x) + dx, i64::from(at.y) + dy].map(|t| t * UNIT);
            self.to_draw(world_pos(sim))
        };
        [corner(0, 0), corner(1, 0), corner(1, 1), corner(0, 1)]
    }

    /// The draw-space rise of `z` elevation steps, times the raw unit.
    fn rise(self, z: Fx) -> i128 {
        i128::from(z.raw()) * i128::from(self.level.raw())
    }
}

fn clamp_i64(v: i128) -> i64 {
    v.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
}
