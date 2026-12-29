//! Deterministic broad phase: conservative bounds and ascending collider-ID candidates.

use crate::*;
use std::collections::{BTreeMap, BTreeSet};

type Bounds = (Vec2Fx, Vec2Fx);

struct Entry {
    body: BodyId,
    boxes: Vec<Bounds>,
    cells: Vec<Option<TileCoord>>,
    segments: Vec<Option<u32>>,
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

enum Mode {
    All,
    Pairs,
    Tiles,
    Segments,
}

pub(crate) struct Candidates {
    pub pairs: Vec<(ColliderId, ColliderId)>,
    pub tiles: Vec<(ColliderId, ColliderId, TileCoord)>,
    pub segments: Vec<(ColliderId, ColliderId, u32)>,
}

#[derive(Clone, Copy)]
struct Proxy {
    id: ColliderId,
    lo: [i32; 2],
    hi: [i32; 2],
    cell: Option<TileCoord>,
    segment: Option<u32>,
}

impl BroadPhase {
    pub(crate) fn candidates(&self) -> Candidates {
        self.sweep(Mode::All)
    }

    fn sweep(&self, mode: Mode) -> Candidates {
        let mut boxes = Vec::with_capacity(self.entries.len());
        let mut min = [i32::MAX; 2];
        let mut max = [i32::MIN; 2];
        for (&id, e) in &self.entries {
            for (i, &(a, b)) in e.boxes.iter().enumerate() {
                let lo = [a.x.0, a.y.0];
                let hi = [b.x.0, b.y.0];
                for k in 0..2 {
                    min[k] = min[k].min(lo[k]);
                    max[k] = max[k].max(hi[k]);
                }
                boxes.push(Proxy {
                    id,
                    lo,
                    hi,
                    cell: e.cells[i],
                    segment: e.segments[i],
                });
            }
        }
        // Sweep along the wider axis. The ordered sets hide traversal order
        // and coalesce multiple bounds belonging to the same collider pair.
        let axis = usize::from(max[1].abs_diff(min[1]) > max[0].abs_diff(min[0]));
        let other = 1 - axis;
        boxes.sort_unstable_by_key(|p| p.lo[axis]);
        let mut pairs = BTreeSet::new();
        let mut tiles = BTreeSet::new();
        let mut segments = BTreeSet::new();
        for (i, a) in boxes.iter().enumerate() {
            for b in &boxes[i + 1..] {
                if b.lo[axis] > a.hi[axis] {
                    break;
                }
                if a.id == b.id || a.lo[other] > b.hi[other] || b.lo[other] > a.hi[other] {
                    continue;
                }
                let (first, second) = (a.id.min(b.id), a.id.max(b.id));
                if matches!(mode, Mode::All | Mode::Pairs) {
                    pairs.insert((first, second));
                }
                if matches!(mode, Mode::All | Mode::Tiles)
                    && let (Some(tile), None) | (None, Some(tile)) = (a.cell, b.cell)
                {
                    tiles.insert((first, second, tile));
                }
                if matches!(mode, Mode::All | Mode::Segments)
                    && a.cell.is_none()
                    && b.cell.is_none()
                {
                    match (a.segment, b.segment) {
                        (None, Some(k)) => {
                            segments.insert((a.id, b.id, k));
                        }
                        (Some(k), None) => {
                            segments.insert((b.id, a.id, k));
                        }
                        _ => {}
                    }
                }
            }
        }
        Candidates {
            pairs: pairs.into_iter().collect(),
            tiles: tiles.into_iter().collect(),
            segments: segments.into_iter().collect(),
        }
    }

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
                segments: vec![None],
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
                segments: vec![None; cells.len()],
                cells: cells.into_iter().map(Some).collect(),
            },
        );
    }

    /// Adds or replaces an edge or chain collider, one bound per segment, tagged by segment index.
    pub fn insert_segments(
        &mut self,
        id: ColliderId,
        body: BodyId,
        segments: &[(u32, geom::Segment)],
    ) {
        let bound =
            |s: &geom::Segment| Convex::from_parts_unchecked(vec![s.a, s.b], Fx::ZERO).bounds();
        self.entries.insert(
            id,
            Entry {
                body,
                boxes: segments.iter().map(|(_, s)| bound(s)).collect(),
                cells: vec![None; segments.len()],
                segments: segments.iter().map(|&(index, _)| Some(index)).collect(),
            },
        );
    }

    /// Candidate `(convex, edge or chain, segment index)` pairs, ascending; segments pair only with
    /// convex colliders.
    pub fn segment_pairs(&self) -> Vec<(ColliderId, ColliderId, u32)> {
        self.sweep(Mode::Segments).segments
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
            _ => false,
        }
    }

    /// Candidate convex-to-tile cell pairs, one per overlapping solid cell.
    ///
    /// The pair lists the smaller collider ID first and orders cells by ascending tile coordinate,
    /// so the solver sees the same rows whatever the insertion order.
    pub fn tile_cell_pairs(&self) -> Vec<(ColliderId, ColliderId, TileCoord)> {
        self.sweep(Mode::Tiles).tiles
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
        self.sweep(Mode::Pairs).pairs
    }
}
