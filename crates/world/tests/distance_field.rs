use world::{Chunk, ChunkCoord, Tile, TileCoord, TileMap, TileRect, distance_field};

const WALL: Tile = Tile {
    id: 1,
    solid: true,
    opaque: false,
};

fn empty(_: u32, _: ChunkCoord) -> Chunk {
    Chunk::filled(Tile::EMPTY)
}

fn tile(x: i32, y: i32) -> TileCoord {
    TileCoord { x, y }
}

#[test]
fn open_grid_uses_straight_and_diagonal_costs() {
    let map = TileMap::new(0, 0, empty);
    let area = TileRect {
        min: tile(-1, -1),
        size: [5, 5],
    };
    let field = distance_field(&map, &[tile(0, 0)], area, 100);
    for (at, cost) in [
        (tile(0, 0), 0),
        (tile(1, 0), 10),
        (tile(-1, 1), 14),
        (tile(3, 2), 38),
    ] {
        assert_eq!(field.cost(at), Some(cost));
    }
}

#[test]
fn a_wall_can_split_the_area() {
    let mut map = TileMap::new(0, 0, empty);
    for y in 0..3 {
        map.set(tile(1, y), WALL);
    }
    let area = TileRect {
        min: tile(0, 0),
        size: [3, 3],
    };
    let field = distance_field(&map, &[tile(0, 0)], area, 100);
    assert_eq!(field.cost(tile(0, 2)), Some(20));
    assert_eq!(field.cost(tile(1, 0)), None);
    assert_eq!(field.cost(tile(2, 0)), None);
    assert_eq!(field.next_step(tile(2, 0)), None);
}

#[test]
fn next_step_cannot_cut_a_blocked_corner() {
    let mut map = TileMap::new(0, 0, empty);
    let area = TileRect {
        min: tile(0, 0),
        size: [2, 2],
    };
    let target = tile(0, 0);
    let at = tile(1, 1);
    map.set(tile(1, 0), WALL);
    let field = distance_field(&map, &[target], area, 100);
    assert_eq!(field.cost(at), Some(20));
    assert_eq!(field.next_step(at), Some(tile(0, 1)));
}

#[test]
fn each_tile_gets_the_cost_to_its_nearest_target() {
    let map = TileMap::new(0, 0, empty);
    let area = TileRect {
        min: tile(0, 0),
        size: [7, 1],
    };
    let field = distance_field(&map, &[tile(0, 0), tile(6, 0)], area, 100);
    for (x, cost) in [0, 10, 20, 30, 20, 10, 0].into_iter().enumerate() {
        assert_eq!(field.cost(tile(x as i32, 0)), Some(cost));
    }
    assert_eq!(field.next_step(tile(2, 0)), Some(tile(1, 0)));
    assert_eq!(field.next_step(tile(4, 0)), Some(tile(5, 0)));
}

#[test]
fn next_step_walks_downhill_to_a_target() {
    let map = TileMap::new(0, 0, empty);
    let area = TileRect {
        min: tile(0, 0),
        size: [4, 3],
    };
    let target = tile(0, 0);
    let field = distance_field(&map, &[target], area, 100);
    let mut at = tile(3, 2);
    for next in [tile(2, 1), tile(1, 0), target] {
        assert_eq!(field.next_step(at), Some(next));
        assert!(field.cost(next).unwrap() < field.cost(at).unwrap());
        at = next;
    }
    assert_eq!(field.next_step(at), None);
}

#[test]
fn next_step_takes_a_shortest_route_and_breaks_ties_by_coordinate() {
    let map = TileMap::new(0, 0, empty);
    let area = TileRect {
        min: tile(0, 0),
        size: [3, 2],
    };
    let field = distance_field(&map, &[tile(2, 1)], area, 100);
    assert_eq!(field.cost(tile(1, 0)), Some(14));
    assert_eq!(field.cost(tile(1, 1)), Some(10));
    // Both routes cost 24 (14 + 10 and 10 + 14), so the tie goes to the lower coordinate.
    assert_eq!(field.next_step(tile(0, 0)), Some(tile(1, 0)));
}

#[test]
fn rectangle_and_cost_cutoffs_bound_the_field() {
    let map = TileMap::new(0, 0, empty);
    let area = TileRect {
        min: tile(0, 0),
        size: [3, 2],
    };
    let field = distance_field(&map, &[tile(0, 0), tile(3, 0)], area, 20);
    assert_eq!(field.cost(tile(2, 0)), Some(20));
    for at in [tile(2, 1), tile(3, 0), tile(0, -1), tile(0, 2)] {
        assert_eq!(field.cost(at), None);
        assert_eq!(field.next_step(at), None);
    }
}

#[test]
fn empty_areas_and_unusable_targets_leave_no_costs() {
    let mut map = TileMap::new(0, 0, empty);
    let area = TileRect {
        min: tile(0, 0),
        size: [2, 2],
    };
    let open = tile(0, 0);
    let wall = tile(1, 0);
    map.set(wall, WALL);
    let field = distance_field(&map, &[wall, tile(-1, 0)], area, 100);
    assert_eq!(field.cost(wall), None);
    assert_eq!(field.cost(open), None);
    assert_eq!(distance_field(&map, &[], area, 100).cost(open), None);
    let empty = TileRect {
        size: [0, 2],
        ..area
    };
    assert_eq!(distance_field(&map, &[open], empty, 100).cost(open), None);
}

#[test]
fn repeated_fields_and_reordered_targets_agree_including_ties() {
    let map = TileMap::new(0, 0, empty);
    let area = TileRect {
        min: tile(-1, -1),
        size: [3, 3],
    };
    let targets = [tile(-1, 0), tile(0, -1), tile(0, 1)];
    let first = distance_field(&map, &targets, area, 100);
    let repeated = distance_field(&map, &targets, area, 100);
    let reordered = distance_field(
        &map,
        &[targets[2], targets[1], targets[0], targets[2]],
        area,
        100,
    );
    assert_eq!(first.next_step(tile(0, 0)), Some(tile(-1, 0)));
    assert_eq!(first.next_step(tile(1, 0)), Some(tile(0, -1)));
    for x in -1..=1 {
        for y in -1..=1 {
            let at = tile(x, y);
            for other in [&repeated, &reordered] {
                assert_eq!(first.cost(at), other.cost(at));
                assert_eq!(first.next_step(at), other.next_step(at));
            }
        }
    }
}

#[test]
fn field_bounds_handle_extreme_coordinates_and_sizes() {
    let map = TileMap::new(0, 0, empty);
    let target = tile(i32::MAX, i32::MIN);
    let area = TileRect {
        min: tile(i32::MAX - 1, i32::MIN),
        size: [u32::MAX, u32::MAX],
    };
    let field = distance_field(&map, &[target], area, 10);
    assert_eq!(field.cost(tile(i32::MAX - 1, i32::MIN)), Some(10));
    assert_eq!(field.cost(tile(i32::MAX, i32::MIN + 1)), Some(10));
    assert_eq!(field.cost(tile(i32::MAX - 1, i32::MIN + 1)), None);
    assert_eq!(field.cost(tile(i32::MIN, i32::MIN)), None);
}
