//! The shape layer's spatial index (shapes and maps contract, SA-7): a coarse grid of 256-unit
//! cells, keyed by row then column, each holding the IDs of the shapes whose closed bounds touch
//! it. A `ShapeBase` builds one once and shares it; a layer keeps another for its overlay. Every
//! lookup returns a superset in ascending ID, which the caller then tests exactly.

use crate::geometry::WorldAabb;
use crate::shapes::ShapeId;
use std::collections::{BTreeMap, BTreeSet};

/// Cell side in raw units (256 world units); a shape of the largest extent covers 17 by 17 cells.
const CELL_SHIFT: u32 = 24;

#[derive(Clone, Debug, Default)]
pub(crate) struct ShapeIndex {
    cells: BTreeMap<(i64, i64), BTreeSet<ShapeId>>,
}

/// The inclusive cell range a closed raw box touches, as (low, high) `[x, y]` cells.
fn cell_range(min: [i64; 2], max: [i64; 2]) -> ([i64; 2], [i64; 2]) {
    (min.map(|v| v >> CELL_SHIFT), max.map(|v| v >> CELL_SHIFT))
}

impl ShapeIndex {
    pub(crate) fn insert(&mut self, id: ShapeId, bounds: WorldAabb) {
        let (low, high) = cell_range(bounds.min, bounds.max);
        for y in low[1]..=high[1] {
            for x in low[0]..=high[0] {
                self.cells.entry((y, x)).or_default().insert(id);
            }
        }
    }

    pub(crate) fn remove(&mut self, id: ShapeId, bounds: WorldAabb) {
        let (low, high) = cell_range(bounds.min, bounds.max);
        for y in low[1]..=high[1] {
            for x in low[0]..=high[0] {
                if let Some(ids) = self.cells.get_mut(&(y, x)) {
                    ids.remove(&id);
                    if ids.is_empty() {
                        self.cells.remove(&(y, x));
                    }
                }
            }
        }
    }

    /// Adds every ID held by a cell the closed raw box touches, and returns how many index nodes
    /// it visited (occupied cells read plus IDs they held). A box spanning more rows than there
    /// are occupied cells scans the occupied cells instead, so a huge box stays cheap.
    pub(crate) fn candidates(
        &self,
        min: [i64; 2],
        max: [i64; 2],
        out: &mut BTreeSet<ShapeId>,
    ) -> u64 {
        let (low, high) = cell_range(min, max);
        let rows = high[1].saturating_sub(low[1]).saturating_add(1);
        let mut visited = 0u64;
        let mut take = |ids: &BTreeSet<ShapeId>| {
            visited += 1 + ids.len() as u64;
            out.extend(ids);
        };
        if rows > self.cells.len() as i64 {
            let scanned = self.cells.len() as u64;
            let touched = self.cells.iter().filter(|((y, x), _)| {
                (low[1]..=high[1]).contains(y) && (low[0]..=high[0]).contains(x)
            });
            touched.for_each(|(_, ids)| take(ids));
            return visited + scanned;
        }
        for y in low[1]..=high[1] {
            for (_, ids) in self.cells.range((y, low[0])..=(y, high[0])) {
                take(ids);
            }
        }
        visited
    }
}
