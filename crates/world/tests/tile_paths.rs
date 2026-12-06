use world::{Chunk, ChunkCoord, PathError, PathLimits, Tile, TileCoord, TileMap, find_path};

const LIMITS: PathLimits = PathLimits { max_nodes: 128 };
const WALL: Tile = Tile {
    id: 1,
    solid: true,
    opaque: false,
};

fn empty(_: u32, _: ChunkCoord) -> Chunk {
    Chunk::filled(Tile::EMPTY)
}

fn solid(_: u32, _: ChunkCoord) -> Chunk {
    Chunk::filled(WALL)
}

fn tile(x: i32, y: i32) -> TileCoord {
    TileCoord { x, y }
}

#[test]
fn straight_path_includes_both_endpoints() {
    let map = TileMap::new(0, 0, empty);
    assert_eq!(
        find_path(&map, tile(0, 2), tile(3, 2), LIMITS),
        Ok(vec![tile(0, 2), tile(1, 2), tile(2, 2), tile(3, 2)])
    );
}

#[test]
fn takes_the_shortest_route_around_a_wall() {
    let mut map = TileMap::new(0, 0, empty);
    for y in -1..=2 {
        map.set(tile(2, y), WALL);
    }
    assert_eq!(
        find_path(&map, tile(0, 0), tile(4, 0), LIMITS),
        Ok(vec![
            tile(0, 0),
            tile(1, -1),
            tile(1, -2),
            tile(2, -2),
            tile(3, -2),
            tile(4, -1),
            tile(4, 0),
        ])
    );
}

#[test]
fn diagonal_requires_both_orthogonal_tiles_to_be_open() {
    let from = tile(0, 0);
    let to = tile(1, 1);
    for via in [tile(0, 1), tile(1, 0)] {
        let mut map = TileMap::new(0, 0, solid);
        for at in [from, via, to] {
            map.set(at, Tile::EMPTY);
        }
        assert_eq!(find_path(&map, from, to, LIMITS), Ok(vec![from, via, to]));
    }
}

#[test]
fn an_enclosed_goal_is_unreachable_when_the_frontier_empties() {
    let mut map = TileMap::new(0, 0, solid);
    for at in [tile(0, 0), tile(1, 0), tile(3, 0)] {
        map.set(at, Tile::EMPTY);
    }
    assert_eq!(
        find_path(&map, tile(0, 0), tile(3, 0), PathLimits { max_nodes: 2 }),
        Err(PathError::Unreachable)
    );
}

#[test]
fn the_node_budget_includes_start_and_goal() {
    let map = TileMap::new(0, 0, empty);
    let from = tile(0, 0);
    let to = tile(2, 0);
    for max_nodes in [0, 2] {
        assert_eq!(
            find_path(&map, from, to, PathLimits { max_nodes }),
            Err(PathError::TooFar)
        );
    }
    assert_eq!(
        find_path(&map, from, to, PathLimits { max_nodes: 3 }),
        Ok(vec![from, tile(1, 0), to])
    );
}

#[test]
fn an_open_start_equal_to_goal_needs_no_search() {
    let map = TileMap::new(0, 0, empty);
    let at = tile(-4, 2);
    assert_eq!(
        find_path(&map, at, at, PathLimits { max_nodes: 0 }),
        Ok(vec![at])
    );
}

#[test]
fn reports_which_endpoint_is_blocked() {
    let mut map = TileMap::new(0, 0, empty);
    let open = tile(0, 0);
    let wall = tile(1, 0);
    map.set(wall, WALL);
    assert_eq!(
        find_path(&map, wall, open, LIMITS),
        Err(PathError::BlockedStart)
    );
    assert_eq!(
        find_path(&map, open, wall, LIMITS),
        Err(PathError::BlockedGoal)
    );
    assert_eq!(
        find_path(&map, wall, wall, LIMITS),
        Err(PathError::BlockedStart)
    );
}

#[test]
fn path_crosses_a_chunk_boundary() {
    let map = TileMap::new(0, 0, empty);
    assert_eq!(
        find_path(&map, tile(-2, 6), tile(1, 6), LIMITS),
        Ok(vec![tile(-2, 6), tile(-1, 6), tile(0, 6), tile(1, 6)])
    );
}

#[test]
fn equal_cost_routes_use_coordinate_order() {
    let mut map = TileMap::new(0, 0, empty);
    map.set(tile(2, 0), WALL);
    let from = tile(0, 0);
    let to = tile(4, 0);
    let first = find_path(&map, from, to, LIMITS).unwrap();
    let second = find_path(&map, from, to, LIMITS).unwrap();
    assert_eq!(first, second);
    assert_eq!(first, vec![from, tile(1, -1), tile(2, -1), tile(3, -1), to]);
}

#[test]
fn search_handles_tile_coordinate_extremes() {
    let map = TileMap::new(0, 0, empty);
    let from = tile(i32::MIN, i32::MAX);
    let to = tile(i32::MIN + 1, i32::MAX);
    assert_eq!(find_path(&map, from, to, LIMITS), Ok(vec![from, to]));
    assert_eq!(
        find_path(
            &map,
            from,
            tile(i32::MAX, i32::MIN),
            PathLimits { max_nodes: 1 }
        ),
        Err(PathError::TooFar)
    );
}
