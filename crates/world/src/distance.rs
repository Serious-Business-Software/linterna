use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

use crate::path::open_neighbors;
use crate::{TileCoord, TileMap};

/// A half-open tile rectangle with an inclusive minimum and `[width, height]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TileRect {
    pub min: TileCoord,
    pub size: [u32; 2],
}

impl TileRect {
    pub(crate) fn contains(self, at: TileCoord) -> bool {
        at.x >= self.min.x
            && at.y >= self.min.y
            && self.min.x.abs_diff(at.x) < self.size[0]
            && self.min.y.abs_diff(at.y) < self.size[1]
    }
}

#[derive(Clone, Debug)]
pub struct DistanceField {
    tiles: BTreeMap<TileCoord, FieldTile>,
}

#[derive(Clone, Copy, Debug)]
struct FieldTile {
    cost: u32,
    next: Option<TileCoord>,
}

impl DistanceField {
    /// Returns the shortest cost to any target for a tile reached by the field.
    pub fn cost(&self, at: TileCoord) -> Option<u32> {
        self.tiles.get(&at).map(|tile| tile.cost)
    }

    /// Chooses the legal neighbor on a shortest route: the lowest neighbor cost plus step cost. Ties
    /// prefer lower `x`, then lower `y`. Targets and unreached tiles return `None`.
    pub fn next_step(&self, at: TileCoord) -> Option<TileCoord> {
        self.tiles.get(&at)?.next
    }
}

/// Reusable storage for repeated distance-field builds, so the search frontier is not
/// allocated again for every field.
#[derive(Clone, Debug, Default)]
pub struct DistanceScratch {
    frontier: BinaryHeap<Reverse<(u32, TileCoord)>>,
}

/// Computes distances to open targets inside `area`, up to and including `max_cost`.
/// All steps stay within the rectangle and use the same movement rules as A*.
pub fn distance_field(
    map: &TileMap,
    targets: &[TileCoord],
    area: TileRect,
    max_cost: u32,
) -> DistanceField {
    distance_field_with(
        &mut DistanceScratch::default(),
        map,
        targets,
        area,
        max_cost,
    )
}

/// Computes a distance field using `scratch` for its search frontier. The returned field
/// owns its tiles, so it stays valid when the scratch is used again.
pub fn distance_field_with(
    scratch: &mut DistanceScratch,
    map: &TileMap,
    targets: &[TileCoord],
    area: TileRect,
    max_cost: u32,
) -> DistanceField {
    let mut frontier = std::mem::take(&mut scratch.frontier);
    frontier.clear();
    let mut tiles = BTreeMap::new();
    for &target in targets {
        if area.contains(target) && !map.get(target).solid && !tiles.contains_key(&target) {
            tiles.insert(
                target,
                FieldTile {
                    cost: 0,
                    next: None,
                },
            );
            frontier.push(Reverse((0, target)));
        }
    }

    while let Some(Reverse((cost, at))) = frontier.pop() {
        if tiles[&at].cost != cost {
            continue;
        }
        let mut best_step = None;
        for (next, step_cost) in open_neighbors(map, at, |next| area.contains(next)) {
            let neighbor_cost = tiles.get(&next).map(|tile| tile.cost);
            // Lower-cost neighbors have already settled, so these costs are final.
            if let Some(neighbor_cost) = neighbor_cost
                && neighbor_cost < cost
            {
                // Rank by the route through this neighbour, so every step stays on a shortest route.
                let candidate = (neighbor_cost + step_cost, next);
                best_step = Some(best_step.map_or(candidate, |best| candidate.min(best)));
                continue;
            }
            if let Some(next_cost) = cost.checked_add(step_cost)
                && next_cost <= max_cost
                && neighbor_cost.is_none_or(|known| next_cost < known)
            {
                tiles.insert(
                    next,
                    FieldTile {
                        cost: next_cost,
                        next: None,
                    },
                );
                frontier.push(Reverse((next_cost, next)));
            }
        }
        tiles.get_mut(&at).unwrap().next = best_step.map(|(_, next)| next);
    }
    scratch.frontier = frontier;
    DistanceField { tiles }
}
