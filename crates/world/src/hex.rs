//! Hexagonal maps. Cells are named by axial coordinates [`Hex`] and stored in a
//! [`TileMap`](crate::TileMap) by the offset coordinates a [`HexGrid`] gives them, the same
//! column and row numbers Tiled uses. The square-grid queries do not apply to hex maps; use the
//! hex ones.

use fixed::Fx;
use serde::{Deserialize, Serialize};

use crate::TileCoord;

/// A hex cell in axial coordinates. The third cube coordinate is [`Hex::s`], so that
/// `q + r + s = 0`. Every query is exact for coordinates within a billion of the origin.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct Hex {
    pub q: i32,
    pub r: i32,
}

impl Hex {
    /// The six steps to a neighbour, counter-clockwise from `+q` as drawn: on a pointy-top grid
    /// east, north-east, north-west, west, south-west and south-east.
    pub const DIRECTIONS: [Hex; 6] = [
        Hex::new(1, 0),
        Hex::new(1, -1),
        Hex::new(0, -1),
        Hex::new(-1, 0),
        Hex::new(-1, 1),
        Hex::new(0, 1),
    ];

    pub const fn new(q: i32, r: i32) -> Self {
        Self { q, r }
    }

    /// The third cube coordinate, `-q - r`.
    pub const fn s(self) -> i32 {
        self.q.wrapping_neg().wrapping_sub(self.r)
    }

    /// The neighbour in direction `direction % 6` of [`Hex::DIRECTIONS`].
    pub fn neighbor(self, direction: usize) -> Hex {
        self.plus(Self::DIRECTIONS[direction % 6], 1)
    }

    /// The six neighbours, in the order of [`Hex::DIRECTIONS`].
    pub fn neighbors(self) -> [Hex; 6] {
        Self::DIRECTIONS.map(|step| self.plus(step, 1))
    }

    /// Steps between the two cells.
    pub fn distance(self, other: Hex) -> u32 {
        let dq = i64::from(self.q) - i64::from(other.q);
        let dr = i64::from(self.r) - i64::from(other.r);
        ((dq.abs() + dr.abs() + (dq + dr).abs()) / 2).min(i64::from(u32::MAX)) as u32
    }

    /// The cells exactly `radius` steps away, walking counter-clockwise from the south-west
    /// corner of the ring (`radius` steps in direction 4). Radius zero is the cell itself.
    pub fn ring(self, radius: u32) -> Vec<Hex> {
        if radius == 0 {
            return vec![self];
        }
        let mut at = self.plus(Self::DIRECTIONS[4], radius);
        let mut out = Vec::with_capacity(6 * radius as usize);
        for step in Self::DIRECTIONS {
            for _ in 0..radius {
                out.push(at);
                at = at.plus(step, 1);
            }
        }
        out
    }

    /// Every cell at most `radius` steps away, in ascending `q`, then `r`.
    pub fn within(self, radius: u32) -> Vec<Hex> {
        let radius = i64::from(radius);
        let mut out = Vec::new();
        for dq in -radius..=radius {
            for dr in (-radius).max(-dq - radius)..=radius.min(-dq + radius) {
                out.push(Hex::new(
                    sat(i64::from(self.q) + dq),
                    sat(i64::from(self.r) + dr),
                ));
            }
        }
        out
    }

    /// `self` plus `count` steps of `step`, saturating at the `i32` range.
    pub(crate) fn plus(self, step: Hex, count: u32) -> Hex {
        let count = i64::from(count);
        Hex::new(
            sat(i64::from(self.q) + i64::from(step.q) * count),
            sat(i64::from(self.r) + i64::from(step.r) * count),
        )
    }
}

/// `q` then `r`.
impl game::HashState for Hex {
    fn hash(&self, h: &mut game::StateHasher) {
        h.write_i32(self.q);
        h.write_i32(self.r);
    }
}

/// Which way up a hex is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HexOrientation {
    /// A corner at the top; rows are offset (Tiled's stagger axis `y`).
    PointyTop,
    /// An edge at the top; columns are offset (Tiled's stagger axis `x`).
    FlatTop,
}

/// Which rows (pointy top) or columns (flat top) are pushed half a cell right or down.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HexOffset {
    Odd,
    Even,
}

/// How a hex map is laid out and drawn: the orientation, the offset parity of its stored
/// columns and rows, and each cell's size in draw units.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HexGrid {
    orientation: HexOrientation,
    offset: HexOffset,
    width: Fx,
    height: Fx,
    side: Fx,
}

impl HexGrid {
    /// A grid of cells `width` by `height` draw units (their bounding box), with the regular
    /// shape: the edges along the long axis are half its length.
    ///
    /// # Panics
    ///
    /// When either size is not above one raw unit.
    pub fn new(orientation: HexOrientation, offset: HexOffset, width: Fx, height: Fx) -> Self {
        assert!(
            width.raw() > 1 && height.raw() > 1,
            "a hex cell needs a width and height above one raw unit, got {width:?} by {height:?}"
        );
        let long = match orientation {
            HexOrientation::PointyTop => height,
            HexOrientation::FlatTop => width,
        };
        Self {
            orientation,
            offset,
            width,
            height,
            side: Fx(long.raw() / 2),
        }
    }

    /// This grid with the edges along the long axis `side` long (Tiled's hex side length),
    /// clamped to that axis.
    pub fn with_side(self, side: Fx) -> Self {
        let long = match self.orientation {
            HexOrientation::PointyTop => self.height,
            HexOrientation::FlatTop => self.width,
        };
        Self {
            side: side.clamp(Fx::ZERO, long),
            ..self
        }
    }

    pub fn orientation(self) -> HexOrientation {
        self.orientation
    }

    pub fn offset(self) -> HexOffset {
        self.offset
    }

    pub fn width(self) -> Fx {
        self.width
    }

    pub fn height(self) -> Fx {
        self.height
    }

    pub fn side(self) -> Fx {
        self.side
    }

    /// The column and row a cell is stored at.
    pub fn to_offset(self, hex: Hex) -> TileCoord {
        let (q, r) = (i64::from(hex.q), i64::from(hex.r));
        match self.orientation {
            HexOrientation::PointyTop => TileCoord {
                x: sat(q + self.shift(r)),
                y: sat(r),
            },
            HexOrientation::FlatTop => TileCoord {
                x: sat(q),
                y: sat(r + self.shift(q)),
            },
        }
    }

    /// The cell stored at column `at.x` and row `at.y`.
    pub fn from_offset(self, at: TileCoord) -> Hex {
        let (x, y) = (i64::from(at.x), i64::from(at.y));
        match self.orientation {
            HexOrientation::PointyTop => Hex::new(sat(x - self.shift(y)), sat(y)),
            HexOrientation::FlatTop => Hex::new(sat(x), sat(y - self.shift(x))),
        }
    }

    /// How far the offset coordinate moves for the staggered index `n`.
    fn shift(self, n: i64) -> i64 {
        match self.offset {
            HexOffset::Odd => (n - (n & 1)) / 2,
            HexOffset::Even => (n + (n & 1)) / 2,
        }
    }
}

pub(crate) fn sat(v: i64) -> i32 {
    v.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}
