//! Committed sensor overlap sets and their sorted edges.
//!
//! A tick's events are the symmetric difference between the previous and current sets of pairs
//! that overlap with positive area: additions emit one Enter and removals one Exit, sorted by the
//! two ascending collider IDs.

use crate::*;
use std::collections::BTreeSet;

/// One collider's committed state for sensor overlap tests.
#[derive(Clone, Copy, Debug)]
pub struct SensorCandidate<'a> {
    pub collider: ColliderView,
    pub shape: &'a Convex,
}

/// One tile map collider's committed state for sensor overlap tests.
#[derive(Clone, Copy, Debug)]
pub struct TileSensorCandidate<'a> {
    pub collider: ColliderView,
    pub bounds: TileRect,
    pub solid: &'a [TileCoord],
}

impl<'a> TileSensorCandidate<'a> {
    pub const fn new(collider: ColliderView, bounds: TileRect, solid: &'a [TileCoord]) -> Self {
        Self {
            collider,
            bounds,
            solid,
        }
    }

    /// Borrows a tile map view as a sensor candidate.
    pub fn from_view(collider: ColliderView, view: TileMapCollider<'a>) -> Self {
        Self::new(collider, view.bounds, view.solid)
    }
}

/// Sensor pairs at a committed tick, in ascending collider-ID order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SensorSet {
    pairs: BTreeSet<(ColliderId, ColliderId)>,
}

impl SensorSet {
    /// Tick zero has an empty set.
    pub fn empty() -> Self {
        Self::default()
    }

    /// Collects the positive-area, mask-eligible pairs from committed collider state.
    pub fn gather(candidates: &[SensorCandidate<'_>]) -> Self {
        let mut pairs = BTreeSet::new();
        for (i, first) in candidates.iter().enumerate() {
            for second in &candidates[i + 1..] {
                if !sensor_pair(first.collider, second.collider) {
                    continue;
                }
                if penetrates(first.shape, second.shape) {
                    pairs.insert(ordered(first.collider.id, second.collider.id));
                }
            }
        }
        Self { pairs }
    }

    /// Collects positive-area sensor pairs from convex and tile map candidates.
    pub fn gather_with_tiles(
        candidates: &[SensorCandidate<'_>],
        tiles: &[TileSensorCandidate<'_>],
    ) -> Self {
        let mut pairs = Self::gather(candidates).pairs;
        for candidate in candidates {
            for tile in tiles {
                if sensor_pair(candidate.collider, tile.collider)
                    && TileMapCollider::new(tile.bounds, tile.solid).overlaps(candidate.shape)
                {
                    pairs.insert(ordered(candidate.collider.id, tile.collider.id));
                }
            }
        }
        for (i, first) in tiles.iter().enumerate() {
            for second in &tiles[i + 1..] {
                if sensor_pair(first.collider, second.collider)
                    && shares_solid_area(*first, *second)
                {
                    pairs.insert(ordered(first.collider.id, second.collider.id));
                }
            }
        }
        Self { pairs }
    }

    /// Enter for pairs added since `previous`, Exit for pairs removed, sorted by pair.
    pub fn transitions(&self, next: &Self) -> Vec<SensorEvent> {
        let mut events = Vec::new();
        for &(first, second) in self.pairs.difference(&next.pairs) {
            events.push(SensorEvent {
                pair: [first, second],
                edge: SensorEdge::Exit,
            });
        }
        for &(first, second) in next.pairs.difference(&self.pairs) {
            events.push(SensorEvent {
                pair: [first, second],
                edge: SensorEdge::Enter,
            });
        }
        events.sort_unstable_by_key(|event| (event.pair[0], event.pair[1]));
        events
    }

    /// [`Self::transitions`] for a batch that removed and inserted again the `reinserted` keyed
    /// colliders: each pair one of them stays in leaves and enters again, `Exit` before `Enter`.
    pub fn transitions_reinserted(
        &self,
        next: &Self,
        reinserted: &BTreeSet<ColliderId>,
    ) -> Vec<SensorEvent> {
        let mut events = self.transitions(next);
        for &(first, second) in self.pairs.intersection(&next.pairs) {
            if reinserted.contains(&first) || reinserted.contains(&second) {
                for edge in [SensorEdge::Exit, SensorEdge::Enter] {
                    let pair = [first, second];
                    events.push(SensorEvent { pair, edge });
                }
            }
        }
        // Stable, so a pair's Exit stays before its Enter.
        events.sort_by_key(|event| event.pair);
        events
    }

    /// Membership in either order. Pair storage always lists the smaller ID first.
    pub fn contains(&self, first: ColliderId, second: ColliderId) -> bool {
        self.pairs.contains(&ordered(first, second))
    }

    pub fn pairs(&self) -> impl Iterator<Item = (ColliderId, ColliderId)> + '_ {
        self.pairs.iter().copied()
    }

    pub fn len(&self) -> usize {
        self.pairs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pairs.is_empty()
    }
}

fn ordered(first: ColliderId, second: ColliderId) -> (ColliderId, ColliderId) {
    if first <= second {
        (first, second)
    } else {
        (second, first)
    }
}

fn penetrates(first: &Convex, second: &Convex) -> bool {
    contact(first, second).is_some_and(|contact| contact.depth > Fx::ZERO)
}

fn shares_solid_area(first: TileSensorCandidate<'_>, second: TileSensorCandidate<'_>) -> bool {
    first.solid.iter().copied().any(|at| {
        tile_in_bounds(first.bounds, at)
            && tile_in_bounds(second.bounds, at)
            && second.solid.contains(&at)
    })
}
