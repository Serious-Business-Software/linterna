//! Movement ranges against a search that keeps whole records, also at the corners of the map.

use fixed::{Fx, rand};
use std::collections::{BTreeMap, BTreeSet};
use world::{
    Chunk, ChunkCoord, Hex, HexGrid, HexOffset, HexOrientation, Tile, TileMap, hex_move_range,
};

fn empty(_: u32, _: ChunkCoord) -> Chunk {
    Chunk::filled(Tile::EMPTY)
}

/// Blocked, or the number of the tile.
fn cost(tile: Tile) -> Option<u32> {
    (!tile.solid).then_some(u32::from(tile.id))
}

/// Each cell with its cost and predecessor: the cheapest first, then by `q` and `r`.
fn plain(map: &TileMap, grid: HexGrid, from: Hex, budget: u32) -> BTreeMap<Hex, (u32, Hex)> {
    let mut cells = BTreeMap::from([(from, (0, from))]);
    let mut open = BTreeSet::from([(0, from)]);
    while let Some((spent, at)) = open.pop_first() {
        for next in at.neighbors() {
            let Some(step) = cost(map.get(grid.to_offset(next))) else {
                continue;
            };
            let total = spent + step.max(1);
            let known = cells.get(&next).copied();
            if total > budget || known.is_some_and(|(known, _)| known <= total) {
                continue;
            }
            if let Some((known, _)) = known {
                open.remove(&(known, next));
            }
            cells.insert(next, (total, at));
            open.insert((total, next));
        }
    }
    cells
}

#[test]
fn a_range_has_the_costs_and_ways_of_a_plain_search() {
    const ENDS: [i32; 3] = [i32::MIN, 5, i32::MAX];
    let corners = ENDS.iter().flat_map(|&q| ENDS.map(|r| Hex::new(q, r)));
    for (i, from) in (0u32..).zip(corners) {
        let orientation = [HexOrientation::FlatTop, HexOrientation::PointyTop][i as usize % 2];
        let grid = HexGrid::new(
            orientation,
            HexOffset::Even,
            Fx::from_int(32),
            Fx::from_int(28),
        );
        let mut map = TileMap::new(0, 0, empty);
        for (n, at) in (0u32..).zip((0..24).flat_map(|radius| from.ring(radius))) {
            let roll = rand(1, i, n, 0) % 8;
            let tile = Tile {
                id: (roll % 5) as _,
                solid: roll == 7,
                opaque: false,
            };
            map.set(grid.to_offset(at), tile);
        }
        for budget in [0, 1, 7, 8, 30, 127, 128, 129] {
            let range = hex_move_range(&map, grid, from, budget, cost);
            let want = plain(&map, grid, from, budget);
            let costs: Vec<_> = want.iter().map(|(&at, &(cost, _))| (at, cost)).collect();
            assert!(range.cells().eq(costs), "{from:?} with {budget}");
            // A large range has too many ways to walk them all.
            let some = if budget > 30 { 97 } else { 1 };
            for (&at, &(_, parent)) in want.iter().step_by(some) {
                let way = range.path_to(at).unwrap();
                let before = way.len().checked_sub(2).map_or(from, |n| way[n]);
                assert_eq!(before, parent, "{at:?} from {from:?} with {budget}");
            }
        }
    }
}
