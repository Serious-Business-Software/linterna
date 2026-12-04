//! Deterministic broad phase: conservative bounds and ascending collider-ID candidates.

use crate::*;
use std::collections::BTreeMap;

struct Entry {
    body: BodyId,
    min: Vec2Fx,
    max: Vec2Fx,
}

/// Collider bounds for the broad phase.
///
/// Candidates are conservative: bounds that only touch still pair, and a pair lists the smaller
/// collider ID first. The candidate list is sorted ascending whatever the insertion order, so
/// solve and event order never depends on how the world was built.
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
        let (min, max) = shape.bounds();
        self.entries.insert(id, Entry { body, min, max });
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
        let mut order: Vec<(ColliderId, &Entry)> = self
            .entries
            .iter()
            .map(|(&id, entry)| (id, entry))
            .collect();
        order.sort_unstable_by_key(|(id, entry)| (entry.min.x.0, id.0));
        let mut pairs = Vec::new();
        for i in 0..order.len() {
            let (first, a) = order[i];
            for &(second, b) in &order[i + 1..] {
                if b.min.x.0 > a.max.x.0 {
                    break;
                }
                if a.min.y.0 <= b.max.y.0 && b.min.y.0 <= a.max.y.0 {
                    pairs.push(if first < second {
                        (first, second)
                    } else {
                        (second, first)
                    });
                }
            }
        }
        pairs.sort_unstable();
        pairs
    }
}
