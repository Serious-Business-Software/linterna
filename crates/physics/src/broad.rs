//! Deterministic broad phase: conservative bounds and ascending collider-ID candidates.

use crate::*;
use std::collections::{BTreeMap, BTreeSet};

type Bounds = (Vec2Fx, Vec2Fx);

struct Entry {
    body: BodyId,
    boxes: Vec<Bounds>,
    cells: Vec<Option<TileCoord>>,
}

/// Collider bounds for the broad phase.
///
/// Candidates are conservative: bounds that only touch still pair, and a pair lists the smaller
/// collider ID first. A tile map contributes one bound per solid cell, so holes never create a
/// candidate. The candidate list is sorted ascending whatever the insertion order, so solve and
/// event order never depends on how the world was built.
#[derive(Default)]
pub struct BroadPhase {
    entries: BTreeMap<ColliderId, Entry>,
}

impl BroadPhase {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a collider or replaces its bounds.
    pub fn insert(&mut self, id: ColliderId, body: BodyId, shape: &Convex) {
        self.entries.insert(
            id,
            Entry {
                body,
                boxes: vec![shape.bounds()],
                cells: vec![None],
            },
        );
    }

    /// Adds or replaces a collider whose bounds are the solid cells of a tile map.
    pub fn insert_tiles(
        &mut self,
        id: ColliderId,
        body: BodyId,
        bounds: TileRect,
        solid: &[TileCoord],
    ) {
        let cells: Vec<TileCoord> = solid
            .iter()
            .copied()
            .filter(|&at| tile_in_bounds(bounds, at))
            .collect();
        let boxes = cells.iter().copied().map(tile_bounds).collect();
        self.entries.insert(
            id,
            Entry {
                body,
                boxes,
                cells: cells.into_iter().map(Some).collect(),
            },
        );
    }

    /// Inserts a tile map collider shape. Returns false for a convex shape.
    pub fn insert_tile_shape(
        &mut self,
        id: ColliderId,
        body: BodyId,
        shape: &ColliderShape,
    ) -> bool {
        match shape {
            ColliderShape::TileMap { bounds, solid } => {
                self.insert_tiles(id, body, *bounds, solid);
                true
            }
            ColliderShape::Convex(_) => false,
        }
    }

    /// Candidate convex-to-tile cell pairs, one per overlapping solid cell.
    ///
    /// The pair lists the smaller collider ID first and orders cells by ascending tile coordinate,
    /// so the solver sees the same rows whatever the insertion order.
    pub fn tile_cell_pairs(&self) -> Vec<(ColliderId, ColliderId, TileCoord)> {
        let mut boxes: Vec<(ColliderId, Vec2Fx, Vec2Fx, Option<TileCoord>)> = Vec::new();
        for (&id, entry) in &self.entries {
            for (&(min, max), &cell) in entry.boxes.iter().zip(&entry.cells) {
                boxes.push((id, min, max, cell));
            }
        }
        boxes.sort_unstable_by_key(|&(id, min, _, _)| (min.x.0, id.0, min.y.0));
        let mut pairs = BTreeSet::new();
        for i in 0..boxes.len() {
            let (first, a_min, a_max, a_cell) = boxes[i];
            for &(second, b_min, b_max, b_cell) in &boxes[i + 1..] {
                if b_min.x.0 > a_max.x.0 {
                    break;
                }
                if first == second || a_min.y.0 > b_max.y.0 || b_min.y.0 > a_max.y.0 {
                    continue;
                }
                let tile = match (a_cell, b_cell) {
                    (Some(tile), None) | (None, Some(tile)) => tile,
                    _ => continue,
                };
                pairs.insert(if first < second {
                    (first, second, tile)
                } else {
                    (second, first, tile)
                });
            }
        }
        pairs.into_iter().collect()
    }

    pub fn remove(&mut self, id: ColliderId) {
        self.entries.remove(&id);
    }

    pub fn body(&self, id: ColliderId) -> Option<BodyId> {
        self.entries.get(&id).map(|entry| entry.body)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Candidate pairs, sorted ascending, each with the smaller collider ID first.
    pub fn pairs(&self) -> Vec<(ColliderId, ColliderId)> {
        let mut boxes: Vec<(ColliderId, Vec2Fx, Vec2Fx)> = Vec::new();
        for (&id, entry) in &self.entries {
            for &(min, max) in &entry.boxes {
                boxes.push((id, min, max));
            }
        }
        boxes.sort_unstable_by_key(|&(id, min, max)| (min.x.0, id.0, min.y.0, max.x.0, max.y.0));
        let mut pairs = BTreeSet::new();
        for i in 0..boxes.len() {
            let (first, a_min, a_max) = boxes[i];
            for &(second, b_min, b_max) in &boxes[i + 1..] {
                if b_min.x.0 > a_max.x.0 {
                    break;
                }
                if first == second || a_min.y.0 > b_max.y.0 || b_min.y.0 > a_max.y.0 {
                    continue;
                }
                pairs.insert(if first < second {
                    (first, second)
                } else {
                    (second, first)
                });
            }
        }
        pairs.into_iter().collect()
    }
}
