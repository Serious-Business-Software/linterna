use world::{Chunk, ChunkCoord, NoiseEvent, Tile, TileCoord, TileMap, TileRect, noise_field};

const WALL: Tile = Tile {
    id: 20,
    solid: true,
    opaque: false,
};
const DOOR: Tile = Tile {
    id: 30,
    solid: true,
    opaque: true,
};

fn empty(_: u32, _: ChunkCoord) -> Chunk {
    Chunk::filled(Tile::EMPTY)
}

fn tile(x: i32, y: i32) -> TileCoord {
    TileCoord { x, y }
}

fn event(x: i32, y: i32, loudness: u32) -> NoiseEvent {
    NoiseEvent {
        at: tile(x, y),
        loudness,
    }
}

fn area(x: i32, y: i32, width: u32, height: u32) -> TileRect {
    TileRect {
        min: tile(x, y),
        size: [width, height],
    }
}

#[test]
fn open_field_loses_ten_straight_and_fourteen_diagonally() {
    let map = TileMap::new(0, 0, empty);
    let origin = event(0, 0, 48);
    let field = noise_field(&map, &[origin], area(-4, -4, 9, 9), &|_| 100);
    for (at, loudness) in [
        (tile(0, 0), 48),
        (tile(1, 0), 38),
        (tile(-1, 1), 34),
        (tile(2, -1), 24),
        (tile(-3, -3), 6),
    ] {
        assert_eq!(field.heard(at), loudness);
        assert_eq!(field.source(at), Some(origin.at));
    }
    assert_eq!(field.heard(tile(2, 2)), 20);
    assert_eq!(field.heard(tile(4, 2)), 0);
    assert_eq!(field.source(tile(4, 2)), None);
}

#[test]
fn two_solid_tiles_each_damp_the_sound_by_their_material() {
    let mut map = TileMap::new(0, 0, empty);
    let events = [event(0, 0, 100)];
    let bounds = area(0, 0, 4, 1);
    let damping = |tile: Tile| u32::from(tile.id);
    let open = noise_field(&map, &events, bounds, &damping);
    map.set(tile(1, 0), WALL);
    map.set(tile(2, 0), DOOR);
    let damped = noise_field(&map, &events, bounds, &damping);

    assert_eq!(open.heard(tile(3, 0)), 70);
    assert_eq!(damped.heard(tile(1, 0)), 70);
    assert_eq!(damped.heard(tile(2, 0)), 30);
    assert_eq!(damped.heard(tile(3, 0)), 20);
    assert_eq!(damped.source(tile(3, 0)), Some(tile(0, 0)));
}

#[test]
fn sound_takes_a_louder_detour_through_an_opening() {
    let mut map = TileMap::new(0, 0, empty);
    map.set(tile(1, 0), WALL);
    let bounds = area(0, 0, 3, 2);
    let field = noise_field(&map, &[event(0, 0, 100)], bounds, &|_| 50);

    // Four straight steps through the opening beat the routes that touch the wall.
    assert_eq!(field.heard(tile(2, 0)), 60);
    assert_eq!(field.source(tile(2, 0)), Some(tile(0, 0)));
}

#[test]
fn both_solid_side_tiles_damp_a_diagonal_corner_crossing() {
    let mut map = TileMap::new(0, 0, empty);
    map.set(tile(1, 0), WALL);
    map.set(tile(0, 1), DOOR);
    let field = noise_field(&map, &[event(0, 0, 40)], area(0, 0, 2, 2), &|tile| {
        if tile == WALL { 3 } else { 4 }
    });

    assert_eq!(field.heard(tile(1, 1)), 19);
    assert_eq!(field.source(tile(1, 1)), Some(tile(0, 0)));
}

#[test]
fn the_strongest_arrival_wins_at_each_tile() {
    let map = TileMap::new(0, 0, empty);
    let events = [event(0, 0, 75), event(5, 0, 50)];
    let field = noise_field(&map, &events, area(0, 0, 6, 1), &|_| 0);

    assert_eq!(field.heard(tile(3, 0)), 45);
    assert_eq!(field.source(tile(3, 0)), Some(tile(0, 0)));
    assert_eq!(field.heard(tile(4, 0)), 40);
    assert_eq!(field.source(tile(4, 0)), Some(tile(5, 0)));
}

#[test]
fn equal_arrivals_choose_the_lowest_source_coordinate_independent_of_order() {
    let map = TileMap::new(0, 0, empty);
    let left = event(-1, 0, 40);
    let right = event(1, 0, 40);
    let bounds = area(-2, -2, 5, 5);
    let first = noise_field(&map, &[left, right], bounds, &|_| 20);
    let repeated = noise_field(&map, &[left, right], bounds, &|_| 20);
    let reordered = noise_field(&map, &[right, left, right], bounds, &|_| 20);

    for y in -2..=2 {
        let at = tile(0, y);
        assert_eq!(first.source(at), Some(left.at));
    }
    for x in -2..=2 {
        for y in -2..=2 {
            let at = tile(x, y);
            for other in [&repeated, &reordered] {
                assert_eq!(first.heard(at), other.heard(at));
                assert_eq!(first.source(at), other.source(at));
            }
        }
    }
}

#[test]
fn rectangle_bounds_ignore_outside_sources_and_queries() {
    let map = TileMap::new(0, 0, empty);
    let events = [event(-2, 0, 40), event(0, 0, 1000)];
    let field = noise_field(&map, &events, area(-2, 0, 2, 1), &|_| 0);

    assert_eq!(field.heard(tile(-1, 0)), 30);
    assert_eq!(field.source(tile(-1, 0)), Some(tile(-2, 0)));
    for at in [tile(-3, 0), tile(0, 0), tile(-1, -1), tile(-1, 1)] {
        assert_eq!(field.heard(at), 0);
        assert_eq!(field.source(at), None);
    }

    let empty = noise_field(&map, &events, area(-2, 0, 0, 1), &|_| 0);
    assert_eq!(empty.heard(tile(-2, 0)), 0);
    assert_eq!(empty.source(tile(-2, 0)), None);
}

#[test]
fn zero_loudness_and_exhausted_steps_have_no_source() {
    let mut map = TileMap::new(0, 0, empty);
    map.set(tile(1, 0), WALL);
    let bounds = area(0, 0, 4, 1);
    let field = noise_field(&map, &[event(0, 0, 10), event(3, 0, 0)], bounds, &|_| 0);
    let muffled = noise_field(&map, &[event(0, 0, u32::MAX)], bounds, &|_| u32::MAX);

    assert_eq!(field.heard(tile(0, 0)), 10);
    assert_eq!(muffled.heard(tile(0, 0)), u32::MAX);
    for x in 1..=3 {
        for field in [&field, &muffled] {
            assert_eq!(field.heard(tile(x, 0)), 0);
            assert_eq!(field.source(tile(x, 0)), None);
        }
    }
}

#[test]
fn a_source_in_a_solid_tile_emits_and_coordinates_do_not_wrap() {
    let mut map = TileMap::new(0, 0, empty);
    let origin = event(i32::MAX, i32::MIN, 20);
    map.set(origin.at, WALL);
    let bounds = area(i32::MAX - 1, i32::MIN, 2, 2);
    let field = noise_field(&map, &[origin], bounds, &|_| 20);

    assert_eq!(field.heard(origin.at), 20);
    assert_eq!(field.heard(tile(i32::MAX - 1, i32::MIN)), 10);
    assert_eq!(field.heard(tile(i32::MAX - 1, i32::MIN + 1)), 6);
    assert_eq!(
        field.source(tile(i32::MAX - 1, i32::MIN + 1)),
        Some(origin.at)
    );
    assert_eq!(field.source(tile(i32::MIN, i32::MIN)), None);
}

#[test]
fn bounded_and_sparse_propagation_agree_on_walls_and_ties() {
    let mut map = TileMap::new(0, 0, empty);
    for y in -14..=14 {
        if y != 1 {
            map.set(tile(0, y), if y % 2 == 0 { WALL } else { DOOR });
        }
    }
    let events = [event(5, 0, 360), event(-5, 0, 360), event(-5, 0, 360)];
    for i in -31..=31 {
        for p in [tile(-31, i), tile(31, i), tile(i, -31), tile(i, 31)] {
            map.set(p, Tile { id: 99, ..WALL });
        }
    }
    let damping = |t: Tile| {
        if t.id == 99 {
            u32::MAX
        } else {
            u32::from(t.id)
        }
    };
    // Enclose both sources so the extra sparse area cannot provide a detour.
    let bounded = noise_field(&map, &events, area(-32, -32, 65, 65), &damping);
    let sparse = noise_field(&map, &events, area(-200, -200, 401, 401), &damping);
    for x in -32..=32 {
        for y in -32..=32 {
            let at = tile(x, y);
            assert_eq!(bounded.heard(at), sparse.heard(at));
            assert_eq!(bounded.source(at), sparse.source(at));
        }
    }
    assert_eq!(bounded.source(tile(0, 1)), Some(tile(-5, 0)));
}
