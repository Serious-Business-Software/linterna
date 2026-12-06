use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, btree_map::Entry};

use crate::path::neighbor_steps;
use crate::{Tile, TileCoord, TileMap, TileRect};

/// A sound emitted at a tile with the given initial loudness.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoiseEvent {
    pub at: TileCoord,
    pub loudness: u32,
}

/// The strongest audible signal at each reached tile.
#[derive(Clone, Debug)]
pub struct NoiseField {
    heard: BTreeMap<TileCoord, NoiseEvent>,
}

impl NoiseField {
    /// Returns the strongest loudness at `at`, or zero for silence.
    pub fn heard(&self, at: TileCoord) -> u32 {
        self.heard.get(&at).map_or(0, |signal| signal.loudness)
    }

    /// Returns the source of the strongest signal, or `None` for silence.
    /// Equal loudness favors the lowest source coordinate, ordered by `x`, then `y`.
    pub fn source(&self, at: TileCoord) -> Option<TileCoord> {
        self.heard.get(&at).map(|signal| signal.at)
    }
}

/// Spreads positive events within `area`. Every step loses 10 for straight movement
/// or 14 for diagonal movement, plus `damping` for each solid tile it enters or
/// touches at a diagonal corner. A source starts at its full loudness.
pub fn noise_field(
    map: &TileMap,
    events: &[NoiseEvent],
    area: TileRect,
    damping: &impl Fn(Tile) -> u32,
) -> NoiseField {
    let mut frontier: BinaryHeap<_> = events
        .iter()
        .filter(|event| event.loudness > 0 && area.contains(event.at))
        .map(|event| (event.loudness, Reverse(event.at), event.at))
        .collect();
    let mut heard = BTreeMap::new();

    while let Some((loudness, Reverse(source), at)) = frontier.pop() {
        // Every step loses loudness, so the first arrival fixes both the best loudness and source.
        let Entry::Vacant(entry) = heard.entry(at) else {
            continue;
        };
        entry.insert(NoiseEvent {
            at: source,
            loudness,
        });

        for step in neighbor_steps(at) {
            if loudness <= step.cost || !area.contains(step.to) || heard.contains_key(&step.to) {
                continue;
            }
            let mut remaining = loudness - step.cost;
            for crossed in std::iter::once(step.to).chain(step.sides.into_iter().flatten()) {
                let tile = map.get(crossed);
                if tile.solid {
                    remaining = remaining.saturating_sub(damping(tile));
                }
            }
            if remaining > 0 {
                frontier.push((remaining, Reverse(source), step.to));
            }
        }
    }

    NoiseField { heard }
}
