use std::cmp::Ordering;

use fixed::{Fx, WorldPos};

use crate::coords::{UNIT, raw_pos, world_pos};
use crate::{TileCoord, TileMap};

pub const MAX_BOX_EXTENT: Fx = Fx::from_int(16);
pub(crate) const GRID_MIN: i64 = i32::MIN as i64 * UNIT;
pub(crate) const GRID_MAX: i64 = (i32::MAX as i64 + 1) * UNIT;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueryError {
    InvalidBounds,
    OutOfRange,
    BoxLimit,
    SweepLimit,
    InitialOverlap,
    RayLimit,
}

/// A box with positive width and height, stored in wide Q16.16 world coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorldAabb {
    pub(crate) min: [i64; 2],
    pub(crate) max: [i64; 2],
}

impl WorldAabb {
    pub fn new(min: WorldPos, max: WorldPos) -> Result<Self, QueryError> {
        let min = raw_pos(min);
        let max = raw_pos(max);
        check_grid(min)?;
        check_grid(max)?;
        if (0..2).any(|axis| min[axis] >= max[axis]) {
            return Err(QueryError::InvalidBounds);
        }
        Ok(Self { min, max })
    }

    pub fn min(&self) -> WorldPos {
        world_pos(self.min)
    }

    pub fn max(&self) -> WorldPos {
        world_pos(self.max)
    }

    /// Returns true for any contact, including a shared edge or corner.
    pub fn overlaps(&self, other: &Self) -> bool {
        (0..2).all(|axis| self.min[axis] <= other.max[axis] && other.min[axis] <= self.max[axis])
    }

    pub(crate) fn check_extent(self) -> Result<(), QueryError> {
        if (0..2).any(|axis| self.max[axis] - self.min[axis] > i64::from(MAX_BOX_EXTENT.raw())) {
            return Err(QueryError::BoxLimit);
        }
        Ok(())
    }
}

pub(crate) fn check_grid(raw: [i64; 2]) -> Result<(), QueryError> {
    if raw.into_iter().any(|v| !(GRID_MIN..=GRID_MAX).contains(&v)) {
        return Err(QueryError::OutOfRange);
    }
    Ok(())
}

/// Checks for positive-area overlap with a solid tile.
pub fn overlaps_solid(map: &TileMap, bounds: WorldAabb) -> Result<bool, QueryError> {
    bounds.check_extent()?;
    let [left, bottom] = bounds.min.map(|v| v.div_euclid(UNIT) as i32);
    let [right, top] = bounds.max.map(|v| (v - 1).div_euclid(UNIT) as i32);
    for y in bottom..=top {
        for x in left..=right {
            if map.get(TileCoord { x, y }).solid {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

#[derive(Clone, Copy)]
pub(crate) struct Fraction {
    pub(crate) numerator: i64,
    pub(crate) denominator: i64,
}

impl Fraction {
    pub(crate) const ZERO: Self = Self {
        numerator: 0,
        denominator: 1,
    };

    pub(crate) fn cmp(self, other: Self) -> Ordering {
        (i128::from(self.numerator) * i128::from(other.denominator))
            .cmp(&(i128::from(other.numerator) * i128::from(self.denominator)))
    }
}
