use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

use crate::{TileCoord, TileMap};

const STRAIGHT_COST: u32 = 10;
const DIAGONAL_COST: u32 = 14;
const OFFSETS: [(i32, i32); 8] = [
    (-1, -1),
    (-1, 0),
    (-1, 1),
    (0, -1),
    (0, 1),
    (1, -1),
    (1, 0),
    (1, 1),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PathLimits {
    /// Maximum number of tiles settled, including the start and goal of a search.
    pub max_nodes: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathError {
    Unreachable,
    TooFar,
    BlockedStart,
    BlockedGoal,
}

struct SearchTile {
    cost: u64,
    previous: TileCoord,
}

/// Finds a shortest path including both endpoints. An open start equal to the
/// goal needs no search budget.
///
/// A* prefers lower estimated total cost, then lower estimated remaining cost,
/// then lower `x` and `y`. Equal-cost arrivals keep the first predecessor.
pub fn find_path(
    map: &TileMap,
    from: TileCoord,
    to: TileCoord,
    limits: PathLimits,
) -> Result<Vec<TileCoord>, PathError> {
    if map.get(from).solid {
        return Err(PathError::BlockedStart);
    }
    if from == to {
        return Ok(vec![from]);
    }
    if map.get(to).solid {
        return Err(PathError::BlockedGoal);
    }

    let mut tiles = BTreeMap::from([(
        from,
        SearchTile {
            cost: 0,
            previous: from,
        },
    )]);
    let estimate = octile_distance(from, to);
    let mut frontier = BinaryHeap::from([Reverse((estimate, estimate, from))]);
    let mut remaining = limits.max_nodes;
    while let Some(Reverse((total, estimate, at))) = frontier.pop() {
        let cost = total - estimate;
        if tiles[&at].cost != cost {
            continue;
        }
        if remaining == 0 {
            return Err(PathError::TooFar);
        }
        remaining -= 1;
        if at == to {
            let mut path = vec![at];
            let mut current = at;
            while current != from {
                current = tiles[&current].previous;
                path.push(current);
            }
            path.reverse();
            return Ok(path);
        }

        for (next, step_cost) in open_neighbors(map, at, |_| true) {
            let cost = cost + u64::from(step_cost);
            if tiles.get(&next).is_none_or(|tile| cost < tile.cost) {
                tiles.insert(next, SearchTile { cost, previous: at });
                let estimate = octile_distance(next, to);
                frontier.push(Reverse((cost + estimate, estimate, next)));
            }
        }
    }
    Err(PathError::Unreachable)
}

fn octile_distance(from: TileCoord, to: TileCoord) -> u64 {
    let dx = u64::from(from.x.abs_diff(to.x));
    let dy = u64::from(from.y.abs_diff(to.y));
    let diagonal = dx.min(dy);
    let straight = dx.max(dy) - diagonal;
    diagonal * u64::from(DIAGONAL_COST) + straight * u64::from(STRAIGHT_COST)
}

pub(crate) fn open_neighbors<'a>(
    map: &'a TileMap,
    at: TileCoord,
    in_bounds: impl Fn(TileCoord) -> bool + 'a,
) -> impl Iterator<Item = (TileCoord, u32)> + 'a {
    neighbor_steps(at).filter_map(move |step| {
        if !in_bounds(step.to) || map.get(step.to).solid {
            return None;
        }
        let clear = step.sides.is_none_or(|[horizontal, vertical]| {
            !map.get(horizontal).solid && !map.get(vertical).solid
        });
        clear.then_some((step.to, step.cost))
    })
}

pub(crate) struct NeighborStep {
    pub to: TileCoord,
    pub cost: u32,
    pub sides: Option<[TileCoord; 2]>,
}

pub(crate) fn neighbor_steps(at: TileCoord) -> impl Iterator<Item = NeighborStep> {
    OFFSETS.into_iter().filter_map(move |(dx, dy)| {
        let x = at.x.checked_add(dx)?;
        let y = at.y.checked_add(dy)?;
        let diagonal = dx != 0 && dy != 0;
        Some(NeighborStep {
            to: TileCoord { x, y },
            cost: if diagonal {
                DIAGONAL_COST
            } else {
                STRAIGHT_COST
            },
            sides: diagonal.then_some([TileCoord { x, y: at.y }, TileCoord { x: at.x, y }]),
        })
    })
}
