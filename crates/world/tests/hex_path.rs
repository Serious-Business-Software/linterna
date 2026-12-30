use fixed::Fx;
use world::{
    Chunk, ChunkCoord, Hex, HexGrid, HexOffset, HexOrientation, PathError, PathLimits, Tile,
    TileMap, find_hex_path, hex_move_range,
};

fn hex(q: i32, r: i32) -> Hex {
    Hex::new(q, r)
}

fn grid() -> HexGrid {
    HexGrid::new(
        HexOrientation::FlatTop,
        HexOffset::Even,
        Fx::from_int(32),
        Fx::from_int(28),
    )
}

fn empty(_: u32, _: ChunkCoord) -> Chunk {
    Chunk::filled(Tile::EMPTY)
}

const WALL: Tile = Tile {
    id: 1,
    solid: true,
    opaque: true,
};
const SWAMP: Tile = Tile {
    id: 2,
    solid: false,
    opaque: false,
};

fn map(walls: &[Hex], swamps: &[Hex]) -> TileMap {
    let mut map = TileMap::new(0, 0, empty);
    for &at in walls {
        map.set(grid().to_offset(at), WALL);
    }
    for &at in swamps {
        map.set(grid().to_offset(at), SWAMP);
    }
    map
}

/// Walls block, swamp costs three, everything else one.
fn cost(tile: Tile) -> Option<u32> {
    match tile.id {
        1 => None,
        2 => Some(3),
        _ => Some(1),
    }
}

const ROOMY: PathLimits = PathLimits { max_nodes: 10_000 };

fn path_cost(map: &TileMap, path: &[Hex]) -> u32 {
    path[1..]
        .iter()
        .map(|&h| cost(map.get(grid().to_offset(h))).unwrap())
        .sum()
}

#[test]
fn open_paths_are_as_short_as_the_distance() {
    let open = map(&[], &[]);
    let path = find_hex_path(&open, grid(), hex(0, 0), hex(3, 0), ROOMY, cost).unwrap();
    assert_eq!(path, vec![hex(0, 0), hex(1, 0), hex(2, 0), hex(3, 0)]);
    for to in hex(1, -1).within(4) {
        let path = find_hex_path(&open, grid(), hex(0, 0), to, ROOMY, cost).unwrap();
        assert_eq!(path.len(), hex(0, 0).distance(to) as usize + 1);
        assert!(path.windows(2).all(|w| w[0].distance(w[1]) == 1));
        assert_eq!((path[0], *path.last().unwrap()), (hex(0, 0), to));
        assert_eq!(
            find_hex_path(&open, grid(), hex(0, 0), to, ROOMY, cost).unwrap(),
            path
        );
    }
}

#[test]
fn paths_go_around_walls_and_costly_ground() {
    let walls: Vec<Hex> = (-3..=3).map(|r| hex(1, r)).collect();
    let walled = map(&walls, &[]);
    let path = find_hex_path(&walled, grid(), hex(0, 0), hex(2, 0), ROOMY, cost).unwrap();
    assert!(path.iter().all(|h| !walls.contains(h)), "{path:?}");
    assert!(path.windows(2).all(|w| w[0].distance(w[1]) == 1));
    assert!(path.len() > 3);

    let swampy = map(&[], &[hex(1, 0)]);
    let path = find_hex_path(&swampy, grid(), hex(0, 0), hex(2, 0), ROOMY, cost).unwrap();
    assert!(!path.contains(&hex(1, 0)), "{path:?}");
    assert_eq!(path_cost(&swampy, &path), 3);
    let costs_nothing = |_: Tile| Some(0);
    let path = find_hex_path(&swampy, grid(), hex(0, 0), hex(2, 0), ROOMY, costs_nothing);
    assert_eq!(path.unwrap().len(), 3);
}

#[test]
fn blocked_unreachable_and_far_goals_fail() {
    let ring = hex(5, 0).ring(1);
    let map = map(&ring, &[]);
    let search =
        |from, to, max_nodes| find_hex_path(&map, grid(), from, to, PathLimits { max_nodes }, cost);
    assert_eq!(
        search(ring[0], hex(0, 0), 100),
        Err(PathError::BlockedStart)
    );
    assert_eq!(search(hex(0, 0), ring[2], 100), Err(PathError::BlockedGoal));
    assert_eq!(
        search(hex(5, 0), hex(0, 0), 100),
        Err(PathError::Unreachable)
    );
    assert_eq!(search(hex(0, 0), hex(-9, 0), 3), Err(PathError::TooFar));
    assert_eq!(search(hex(0, 0), hex(0, 0), 0), Ok(vec![hex(0, 0)]));
}

#[test]
fn a_move_range_holds_what_the_budget_reaches() {
    let open = map(&[], &[]);
    let range = hex_move_range(&open, grid(), hex(2, -1), 2, cost);
    assert_eq!(range.cells().count(), 19);
    assert!(range.cells().all(|(h, c)| c == h.distance(hex(2, -1))));
    assert_eq!(range.cost(hex(2, -1)), Some(0));
    assert_eq!(range.cost(hex(5, -1)), None);
    assert_eq!(range.path_to(hex(5, -1)), None);

    let swamps = [hex(1, 0), hex(0, 1)];
    let rough = map(&[hex(-1, 0)], &swamps);
    let range = hex_move_range(&rough, grid(), hex(0, 0), 3, cost);
    assert_eq!(range.cost(hex(1, 0)), Some(3));
    assert_eq!(range.cost(hex(-1, 0)), None);
    assert_eq!(range.cost(hex(2, 0)), Some(3));
    let path = range.path_to(hex(2, 0)).unwrap();
    assert_eq!((path[0], *path.last().unwrap()), (hex(0, 0), hex(2, 0)));
    assert_eq!(path_cost(&rough, &path), 3);
    let cells: Vec<_> = range.cells().collect();
    assert!(cells.windows(2).all(|w| w[0].0 < w[1].0));
    assert_eq!(hex_move_range(&rough, grid(), hex(0, 0), 3, cost), range);

    let on_wall = hex_move_range(&rough, grid(), hex(-1, 0), 0, cost);
    assert_eq!(on_wall.cells().collect::<Vec<_>>(), vec![(hex(-1, 0), 0)]);
}

#[test]
fn bounded_range_matches_sparse_costs_paths_and_ties() {
    let start = hex(-17, 21);
    let walls = start.ring(11);
    let rough = map(&walls, &[hex(-16, 21), hex(-17, 20), hex(-15, 21)]);
    let sparse = hex_move_range(&rough, grid(), start, u32::MAX, cost);
    for budget in [8, 12, 128, 129] {
        let range = hex_move_range(&rough, grid(), start, budget, cost);
        let expected: Vec<_> = sparse.cells().filter(|&(_, c)| c <= budget).collect();
        assert_eq!(range.cells().collect::<Vec<_>>(), expected);
        for (at, _) in expected {
            assert_eq!(range.path_to(at), sparse.path_to(at));
        }
    }
}
