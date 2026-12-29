use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, VecDeque};
use std::ops::Deref;

use fixed::{Fx, Vec2Fx, WorldPos};
use serde::{Deserialize, Serialize};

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

/// Which steps a square-grid path may take. Eight-way, the default, also steps diagonally
/// (never cutting a solid corner); four-way only along the axes, as many iso and tactics games
/// move.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PathMoves {
    #[default]
    Eight,
    Four,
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
    find_path_with(map, from, to, limits, PathMoves::Eight)
}

/// [`find_path`] with a choice of moves. With [`PathMoves::Four`] every step is along an axis
/// and costs the same, and the estimate is the Manhattan distance; the tie rules are the same.
pub fn find_path_with(
    map: &TileMap,
    from: TileCoord,
    to: TileCoord,
    limits: PathLimits,
    moves: PathMoves,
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
    let estimate = estimate_cost(moves, from, to);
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

        let allowed = |next: &(TileCoord, u32)| {
            moves == PathMoves::Eight || next.0.x == at.x || next.0.y == at.y
        };
        for (next, step_cost) in open_neighbors(map, at, |_| true).filter(allowed) {
            let cost = cost + u64::from(step_cost);
            if tiles.get(&next).is_none_or(|tile| cost < tile.cost) {
                tiles.insert(next, SearchTile { cost, previous: at });
                let estimate = estimate_cost(moves, next, to);
                frontier.push(Reverse((cost + estimate, estimate, next)));
            }
        }
    }
    Err(PathError::Unreachable)
}

/// A tile path being walked: the tiles still to reach, nearest first. It reads as a slice
/// of those tiles and saves as a plain list of them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PathFollower {
    // Constructed in order and only popped from the front. Never append
    // or rotate here: Deref relies on the remaining tiles being contiguous.
    tiles: VecDeque<TileCoord>,
}

/// One tick of walking a path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PathStep {
    /// The walker's new position.
    pub pos: WorldPos,
    /// From the old position to the centre of the tile walked toward. Its signs give a facing.
    pub heading: Vec2Fx,
    /// Whether the walker landed on that tile's centre this tick, which removed it from the path.
    pub reached: bool,
}

impl PathFollower {
    /// Follows a path from `find_path`, skipping its first tile, which is the start.
    pub fn new(path: Vec<TileCoord>) -> Self {
        let mut tiles = VecDeque::from(path);
        tiles.pop_front();
        Self { tiles }
    }

    /// The last tile of the path, or `None` when nothing is left to walk.
    pub fn goal(&self) -> Option<TileCoord> {
        self.tiles.back().copied()
    }

    /// Moves `pos` up to `speed` toward the centre of the next tile, landing on the centre
    /// and dropping the tile once it is within `speed`. A negative speed counts as zero.
    /// Returns `None` when the path is finished.
    pub fn step(&mut self, pos: WorldPos, speed: Fx) -> Option<PathStep> {
        let next = *self.tiles.front()?;
        let speed = speed.max(Fx::ZERO);
        let heading = next.center() - pos;
        let reached = heading.length_raw() <= speed.raw() as u32;
        let pos = if reached {
            self.tiles.pop_front();
            next.center()
        } else {
            pos + heading.normalize_or_zero() * speed
        };
        Some(PathStep {
            pos,
            heading,
            reached,
        })
    }
}

impl Deref for PathFollower {
    type Target = [TileCoord];

    fn deref(&self) -> &[TileCoord] {
        let (remaining, wrapped) = self.tiles.as_slices();
        debug_assert!(wrapped.is_empty());
        remaining
    }
}

fn estimate_cost(moves: PathMoves, from: TileCoord, to: TileCoord) -> u64 {
    match moves {
        PathMoves::Eight => octile_distance(from, to),
        PathMoves::Four => {
            u64::from(from.x.abs_diff(to.x)) * u64::from(STRAIGHT_COST)
                + u64::from(from.y.abs_diff(to.y)) * u64::from(STRAIGHT_COST)
        }
    }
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
