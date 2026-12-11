//! The shape layer's spatial index (shapes and maps contract, SA-7, SB-17): a grid per level,
//! with cells of 32, 64, 128 and 256 units keyed by row then column, each holding the IDs of
//! the shapes whose closed bounds touch it. A shape lives in the finest level whose cells are
//! wider than its bounds (so it touches at most 2 by 2 cells), or in the 256-unit level, so a
//! dense city of small buildings spreads over small cells while large shapes stay cheap to insert.
//! A `ShapeBase` builds one once and shares it; a layer keeps another for its overlay. Every
//! lookup returns a superset in ascending ID, which the caller then tests exactly.

use crate::geometry::WorldAabb;
use crate::shapes::ShapeId;
use std::collections::{BTreeMap, BTreeSet};

/// Cell side of the finest level in raw units (32 world units); each level doubles it, and the
/// last (256 units) holds every larger shape, which covers at most 17 by 17 of its cells.
const FINE_SHIFT: u32 = 21;
const LEVELS: usize = 4;

#[derive(Clone, Debug, Default)]
pub(crate) struct ShapeIndex {
    levels: [Grid; LEVELS],
}

#[derive(Clone, Debug, Default)]
struct Grid {
    cells: BTreeMap<(i64, i64), BTreeSet<ShapeId>>,
}

fn shift(level: usize) -> u32 {
    FINE_SHIFT + level as u32
}

/// The inclusive cell range a closed raw box touches at `level`, as (low, high) `[x, y]` cells.
fn cell_range(level: usize, min: [i64; 2], max: [i64; 2]) -> ([i64; 2], [i64; 2]) {
    (
        min.map(|v| v >> shift(level)),
        max.map(|v| v >> shift(level)),
    )
}

/// The finest level whose cell side exceeds the bounds' extent on both axes, else the last.
fn level_of(bounds: &WorldAabb) -> usize {
    let extent = (0..2)
        .map(|k| bounds.max[k] - bounds.min[k])
        .max()
        .unwrap_or(0);
    (0..LEVELS)
        .find(|&level| extent < 1 << shift(level))
        .unwrap_or(LEVELS - 1)
}

impl ShapeIndex {
    pub(crate) fn insert(&mut self, id: ShapeId, bounds: WorldAabb) {
        let level = level_of(&bounds);
        let (low, high) = cell_range(level, bounds.min, bounds.max);
        for y in low[1]..=high[1] {
            for x in low[0]..=high[0] {
                self.levels[level]
                    .cells
                    .entry((y, x))
                    .or_default()
                    .insert(id);
            }
        }
    }

    pub(crate) fn remove(&mut self, id: ShapeId, bounds: WorldAabb) {
        let level = level_of(&bounds);
        let cells = &mut self.levels[level].cells;
        let (low, high) = cell_range(level, bounds.min, bounds.max);
        for y in low[1]..=high[1] {
            for x in low[0]..=high[0] {
                if let Some(ids) = cells.get_mut(&(y, x)) {
                    ids.remove(&id);
                    if ids.is_empty() {
                        cells.remove(&(y, x));
                    }
                }
            }
        }
    }

    /// Adds every ID held by a cell the closed raw box touches at any level, and returns how many
    /// index nodes it visited (occupied cells read plus IDs they held). At a level where the box
    /// spans more rows than there are occupied cells, the occupied cells are scanned instead, so a
    /// huge box stays cheap.
    pub(crate) fn candidates(
        &self,
        min: [i64; 2],
        max: [i64; 2],
        out: &mut BTreeSet<ShapeId>,
    ) -> u64 {
        let mut visited = 0u64;
        for (level, grid) in self.levels.iter().enumerate() {
            let (low, high) = cell_range(level, min, max);
            let rows = high[1].saturating_sub(low[1]).saturating_add(1);
            let mut take = |ids: &BTreeSet<ShapeId>| {
                visited += 1 + ids.len() as u64;
                out.extend(ids);
            };
            if rows > grid.cells.len() as i64 {
                let touched = grid.cells.iter().filter(|((y, x), _)| {
                    (low[1]..=high[1]).contains(y) && (low[0]..=high[0]).contains(x)
                });
                touched.for_each(|(_, ids)| take(ids));
                visited += grid.cells.len() as u64;
                continue;
            }
            for y in low[1]..=high[1] {
                for (_, ids) in grid.cells.range((y, low[0])..=(y, high[0])) {
                    take(ids);
                }
            }
        }
        visited
    }
}
