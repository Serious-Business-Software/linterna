//! Paths and movement ranges on hex maps.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

use crate::{Hex, HexGrid, PathError, PathLimits, Tile, TileMap};

/// The cost to step into `hex` under `step_cost`, at least 1, or `None` when it is blocked.
fn enter(
    map: &TileMap,
    grid: HexGrid,
    hex: Hex,
    step_cost: &impl Fn(Tile) -> Option<u32>,
) -> Option<u64> {
    step_cost(map.get(grid.to_offset(hex))).map(|cost| u64::from(cost.max(1)))
}

/// Finds a cheapest path from `from` to `to`, both included. `step_cost(tile)` is the cost to
/// step into a cell (`None` blocks it; costs below 1 count as 1, so `|t| (!t.solid).then_some(1)`
/// counts steps). An open start equal to the goal needs no search budget.
///
/// A* prefers lower estimated total cost, then lower estimated remaining cost (hex distance),
/// then lower `q` and `r`. Equal-cost arrivals keep the first predecessor.
pub fn find_hex_path(
    map: &TileMap,
    grid: HexGrid,
    from: Hex,
    to: Hex,
    limits: PathLimits,
    step_cost: impl Fn(Tile) -> Option<u32>,
) -> Result<Vec<Hex>, PathError> {
    if enter(map, grid, from, &step_cost).is_none() {
        return Err(PathError::BlockedStart);
    }
    if from == to {
        return Ok(vec![from]);
    }
    if enter(map, grid, to, &step_cost).is_none() {
        return Err(PathError::BlockedGoal);
    }
    let mut cells: BTreeMap<Hex, (u64, Hex)> = BTreeMap::from([(from, (0, from))]);
    let estimate = u64::from(from.distance(to));
    let mut frontier = BinaryHeap::from([Reverse((estimate, estimate, from))]);
    let mut remaining = limits.max_nodes;
    while let Some(Reverse((total, estimate, at))) = frontier.pop() {
        let cost = total - estimate;
        if cells[&at].0 != cost {
            continue;
        }
        if remaining == 0 {
            return Err(PathError::TooFar);
        }
        remaining -= 1;
        if at == to {
            return Ok(walk_back(&cells, from, at));
        }
        for next in at.neighbors() {
            let Some(step) = enter(map, grid, next, &step_cost) else {
                continue;
            };
            let cost = cost + step;
            if cells.get(&next).is_none_or(|&(known, _)| cost < known) {
                cells.insert(next, (cost, at));
                let estimate = u64::from(next.distance(to));
                frontier.push(Reverse((cost + estimate, estimate, next)));
            }
        }
    }
    Err(PathError::Unreachable)
}

fn walk_back(cells: &BTreeMap<Hex, (u64, Hex)>, from: Hex, to: Hex) -> Vec<Hex> {
    let mut path = vec![to];
    let mut current = to;
    while current != from {
        current = cells[&current].1;
        path.push(current);
    }
    path.reverse();
    path
}

/// Where a unit can move with a budget, from [`hex_move_range`]: each reachable cell's cheapest
/// cost and the way back to the start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HexRange {
    from: Hex,
    cells: BTreeMap<Hex, (u64, Hex)>,
}

impl HexRange {
    /// The cheapest cost to reach `hex`, or `None` when it is out of range.
    pub fn cost(&self, hex: Hex) -> Option<u32> {
        self.cells.get(&hex).map(|&(cost, _)| cost as u32)
    }

    /// The reachable cells and their costs, in ascending `q`, then `r`. The start is one, at 0.
    pub fn cells(&self) -> impl Iterator<Item = (Hex, u32)> + '_ {
        self.cells
            .iter()
            .map(|(&hex, &(cost, _))| (hex, cost as u32))
    }

    /// A cheapest path from the start to `hex`, both included, or `None` when out of range.
    pub fn path_to(&self, hex: Hex) -> Option<Vec<Hex>> {
        self.cells
            .contains_key(&hex)
            .then(|| walk_back(&self.cells, self.from, hex))
    }
}

// The bounded search only accepts costs up to 128. Store the actual
// predecessor delta (each component is -1, 0 or 1), including at saturated
// map edges where reversing a nominal direction can give the wrong cell.
#[derive(Clone, Copy)]
struct DenseVisit {
    cost: u8,
    delta: u8,
}

impl DenseVisit {
    const UNSEEN: Self = Self {
        cost: u8::MAX,
        delta: 0,
    };

    fn new(at: Hex, cost: u64, parent: Hex) -> Self {
        debug_assert!(cost <= 128);
        let dq = (parent.q - at.q + 1) as u8;
        let dr = (parent.r - at.r + 1) as u8;
        Self {
            cost: cost as u8,
            delta: dq << 2 | dr,
        }
    }

    fn entry(self, at: Hex) -> (u64, Hex) {
        let dq = i32::from(self.delta >> 2) - 1;
        let dr = i32::from(self.delta & 3) - 1;
        (u64::from(self.cost), Hex::new(at.q + dq, at.r + dr))
    }
}

/// Every cell a unit at `from` can reach spending at most `budget`, with `step_cost` as in
/// [`find_hex_path`]. The start is always in range at cost 0, even on a blocked cell. Cells are
/// settled cheapest first, then by lower `q` and `r`, and keep their first cheapest
/// predecessor.
pub fn hex_move_range(
    map: &TileMap,
    grid: HexGrid,
    from: Hex,
    budget: u32,
    step_cost: impl Fn(Tile) -> Option<u32>,
) -> HexRange {
    let budget = u64::from(budget);
    let mut cells = BTreeMap::from([(from, (0, from))]);
    let mut frontier = BinaryHeap::from([Reverse((0u64, from))]);
    // Every step costs at least one and changes q and r by at most one.
    // Only allocate a square for bounded searches that actually spread.
    let width = if budget <= 128 {
        2 * budget as usize + 1
    } else {
        0
    };
    let radius = (width / 2) as i64;
    let index = |at: Hex| {
        let q = i64::from(at.q) - i64::from(from.q) + radius;
        let r = i64::from(at.r) - i64::from(from.r) + radius;
        q as usize * width + r as usize
    };
    let mut dense = Vec::new();
    while let Some(Reverse((cost, at))) = frontier.pop() {
        if width > 0 && dense.is_empty() && cells.len() >= (width * width / 128).max(16) {
            dense.resize(width * width, DenseVisit::UNSEEN);
            for (point, entry) in std::mem::take(&mut cells) {
                dense[index(point)] = DenseVisit::new(point, entry.0, entry.1);
            }
        }
        let known = if dense.is_empty() {
            cells[&at].0
        } else {
            u64::from(dense[index(at)].cost)
        };
        if known != cost || cost == budget {
            continue;
        }
        for next in at.neighbors() {
            let Some(step) = enter(map, grid, next, &step_cost) else {
                continue;
            };
            let cost = cost + step;
            if cost > budget {
                continue;
            }
            if dense.is_empty() {
                if cells.get(&next).is_some_and(|&(known, _)| known <= cost) {
                    continue;
                }
                cells.insert(next, (cost, at));
            } else {
                let entry = &mut dense[index(next)];
                if u64::from(entry.cost) <= cost {
                    continue;
                }
                *entry = DenseVisit::new(next, cost, at);
            }
            frontier.push(Reverse((cost, next)));
        }
    }
    if !dense.is_empty() {
        // Iterate q first, then r, so the ordered result is built in key order.
        cells = dense
            .into_iter()
            .enumerate()
            .filter(|(_, entry)| entry.cost != u8::MAX)
            .map(|(i, entry)| {
                let q = i64::from(from.q) + (i / width) as i64 - radius;
                let r = i64::from(from.r) + (i % width) as i64 - radius;
                let at = Hex::new(q as i32, r as i32);
                (at, entry.entry(at))
            })
            .collect();
    }
    HexRange { from, cells }
}

#[test]
fn dense_visit_round_trips_neighbor_offsets() {
    assert_eq!(std::mem::size_of::<DenseVisit>(), 2);
    for q in [i32::MIN, -1, 0, i32::MAX] {
        for r in [i32::MIN, 0, i32::MAX] {
            let parent = Hex::new(q, r);
            for at in parent.neighbors().into_iter().chain([parent]) {
                for cost in [0, 1, 127, 128] {
                    let visit = DenseVisit::new(at, cost, parent);
                    assert_eq!(visit.entry(at), (cost, parent));
                }
            }
        }
    }
}
