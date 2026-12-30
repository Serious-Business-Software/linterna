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
    let frontier: BinaryHeap<_> = events
        .iter()
        .filter(|event| event.loudness > 0 && area.contains(event.at))
        .map(|event| (event.loudness, Reverse(event.at), event.at))
        .collect();
    // A straight step costs ten. Use the loudest source's potential
    // diameter to avoid allocating for quiet events in large rectangles.
    let cells = u64::from(area.size[0]) * u64::from(area.size[1]);
    let diameter = frontier.peek().map_or(0, |v| u64::from(v.0 / 5));
    if cells <= 65_536 && diameter * diameter >= cells {
        propagate::<true>(map, area, damping, frontier)
    } else {
        propagate::<false>(map, area, damping, frontier)
    }
}

fn propagate<const DENSE: bool>(
    map: &TileMap,
    area: TileRect,
    damping: &impl Fn(Tile) -> u32,
    mut frontier: BinaryHeap<(u32, Reverse<TileCoord>, TileCoord)>,
) -> NoiseField {
    let mut heard = BTreeMap::new();
    // Best queued arrival, or MAX once settled. A propagated signal
    // always loses at least ten, so it cannot collide with the sentinel.
    let mut best = if DENSE {
        vec![0u32; area.size[0] as usize * area.size[1] as usize]
    } else {
        Vec::new()
    };
    let index = |p: TileCoord| {
        area.min.y.abs_diff(p.y) as usize * area.size[0] as usize
            + area.min.x.abs_diff(p.x) as usize
    };

    while let Some((loudness, Reverse(source), at)) = frontier.pop() {
        // Every step loses loudness, so the first arrival fixes both the best loudness and source.
        let event = NoiseEvent {
            at: source,
            loudness,
        };
        if DENSE {
            if std::mem::replace(&mut best[index(at)], u32::MAX) == u32::MAX {
                continue;
            }
            heard.insert(at, event);
        } else {
            let Entry::Vacant(entry) = heard.entry(at) else {
                continue;
            };
            entry.insert(event);
        }

        for step in neighbor_steps(at) {
            if loudness <= step.cost || !area.contains(step.to) {
                continue;
            }
            let done = if DENSE {
                best[index(step.to)] == u32::MAX
            } else {
                heard.contains_key(&step.to)
            };
            if done {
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
                if DENSE {
                    // Let the heap resolve equal loudness by source coordinate.
                    let prior = &mut best[index(step.to)];
                    if remaining < *prior {
                        continue;
                    }
                    *prior = remaining;
                }
                frontier.push((remaining, Reverse(source), step.to));
            }
        }
    }

    NoiseField { heard }
}
