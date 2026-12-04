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
