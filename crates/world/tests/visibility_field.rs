use fixed::rand;
use world::{
    CHUNK_SIZE, Chunk, ChunkCoord, Tile, TileCoord, TileMap, VisibilitySet, visible_tiles,
};

const WALL: Tile = Tile {
    id: 1,
    solid: true,
    opaque: true,
};
const DOOR: Tile = Tile { id: 2, ..WALL };

fn tile(x: i32, y: i32) -> TileCoord {
    TileCoord { x, y }
}

fn empty(_: u32, _: ChunkCoord) -> Chunk {
    Chunk::filled(Tile::EMPTY)
}

fn sight(map: &TileMap, eye: TileCoord, radius: u32) -> VisibilitySet {
    visible_tiles(map, eye, radius, &|tile| tile.opaque)
}

#[test]
fn an_open_room_reveals_every_tile_in_the_circle() {
    let map = TileMap::new(0, 0, empty);
    let eye = tile(-16, 15);
    let seen = sight(&map, eye, 5);
    let mut expected = Vec::new();
    for (x, half_height) in (-5..=5).zip([0, 3, 4, 4, 4, 5, 4, 4, 4, 3, 0]) {
        for y in -half_height..=half_height {
            let at = tile(eye.x + x, eye.y + y);
            assert!(seen.contains(at), "missing {at:?}");
            expected.push(at);
        }
    }
    assert_eq!(seen.iter().collect::<Vec<_>>(), expected);
    assert!(!seen.contains(tile(eye.x + 4, eye.y + 4)));
    assert!(!seen.contains(tile(eye.x, eye.y + 6)));
}

fn divided_room() -> TileMap {
    let mut map = TileMap::new(0, 0, empty);
    for y in -8..=8 {
        map.set(tile(2, y), WALL);
    }
    map.set(tile(2, 0), DOOR);
    map
}

#[test]
fn an_opaque_wall_is_visible_and_hides_the_room_behind_it() {
    let map = divided_room();
    let eye = tile(0, 0);
    let seen = sight(&map, eye, 8);
    assert!(seen.contains(tile(1, 3)));
    assert!(seen.contains(tile(2, 3)));
    assert!(!seen.contains(tile(3, 0)));
    assert!(seen.iter().all(|at| at.x <= 2));
}

#[test]
fn changing_the_doors_opacity_reveals_a_cone() {
    let map = divided_room();
    let seen = visible_tiles(&map, tile(0, 0), 8, &|tile| tile.id == WALL.id);
    for at in [tile(2, 0), tile(3, 0), tile(5, -1), tile(5, 1), tile(8, 0)] {
        assert!(seen.contains(at), "missing {at:?}");
    }
    for at in [tile(3, -1), tile(3, 1), tile(5, -2), tile(5, 2), tile(8, 1)] {
        assert!(!seen.contains(at), "revealed {at:?}");
    }
}

fn seeded_walls(seed: u32, coord: ChunkCoord) -> Chunk {
    let mut chunk = Chunk::filled(Tile::EMPTY);
    for y in 0..CHUNK_SIZE as u8 {
        for x in 0..CHUNK_SIZE as u8 {
            let cell = u32::from(y) * CHUNK_SIZE as u32 + u32::from(x);
            if rand(seed, coord.x as u32, coord.y as u32, cell).is_multiple_of(4) {
                chunk.set([x, y], WALL);
            }
        }
    }
    chunk
}

#[test]
fn sight_between_open_tiles_is_reciprocal_on_seeded_maps() {
    for seed in 0..24 {
        let map = TileMap::new(seed, 0, seeded_walls);
        let fields: Vec<_> = (11..=20)
            .flat_map(|x| (-21..=-12).map(move |y| tile(x, y)))
            .filter(|&at| !map.get(at).opaque)
            .map(|at| (at, sight(&map, at, 5 + seed % 5)))
            .collect();
        for (i, (a, from_a)) in fields.iter().enumerate() {
            for (b, from_b) in &fields[i + 1..] {
                assert_eq!(
                    from_a.contains(*b),
                    from_b.contains(*a),
                    "seed {seed}, {a:?} and {b:?}"
                );
            }
        }
    }
}

#[test]
fn radius_zero_contains_only_the_eye_even_on_an_opaque_tile() {
    let map = divided_room();
    let eye = tile(2, 0);
    let seen = visible_tiles(&map, eye, 0, &|_| {
        panic!("no opacity checks at radius zero")
    });
    assert!(seen.contains(eye));
    assert_eq!(seen.iter().collect::<Vec<_>>(), [eye]);
}

#[test]
fn cache_history_does_not_change_the_sorted_visible_coordinates() {
    let map = TileMap::new(73, 0, seeded_walls);
    let eye = tile(-15, 16);
    let first: Vec<_> = sight(&map, eye, 9).iter().collect();
    for x in 100..200 {
        map.get(tile(x * CHUNK_SIZE as i32, 0));
    }
    let repeated: Vec<_> = sight(&map, eye, 9).iter().collect();
    assert_eq!(first, repeated);
    assert!(first.len() > 1);
    assert!(first.windows(2).all(|pair| pair[0] < pair[1]));
}

#[test]
fn the_field_stops_at_the_limits_of_tile_coordinates() {
    let map = TileMap::new(0, 0, empty);
    let eye = tile(i32::MAX, i32::MIN);
    let seen = sight(&map, eye, 2);
    assert_eq!(
        seen.iter().collect::<Vec<_>>(),
        [
            tile(i32::MAX - 2, i32::MIN),
            tile(i32::MAX - 1, i32::MIN),
            tile(i32::MAX - 1, i32::MIN + 1),
            eye,
            tile(i32::MAX, i32::MIN + 1),
            tile(i32::MAX, i32::MIN + 2),
        ]
    );
}

#[test]
fn even_the_largest_radius_stops_at_surrounding_walls() {
    let mut map = TileMap::new(0, 0, empty);
    for x in -1..=1 {
        for y in -1..=1 {
            if (x, y) != (0, 0) {
                map.set(tile(x, y), WALL);
            }
        }
    }
    let seen = sight(&map, tile(0, 0), u32::MAX);
    let room: Vec<_> = (-1..=1)
        .flat_map(|x| (-1..=1).map(move |y| tile(x, y)))
        .collect();
    assert_eq!(seen.iter().collect::<Vec<_>>(), room);
}

#[test]
fn bitmap_matches_sparse_visibility_for_an_enclosed_room() {
    let mut map = TileMap::new(0, 0, empty);
    for i in -44..=44 {
        for p in [tile(-44, i), tile(44, i), tile(i, -44), tile(i, 44)] {
            map.set(p, WALL);
        }
    }
    for y in -30..20 {
        map.set(tile(7, y), WALL);
    }
    let eye = tile(-2, 3);
    let sparse = sight(&map, eye, 257);
    assert!(sparse.iter().count() > 64);
    assert_eq!(sight(&map, eye, 256), sparse);
    assert_eq!(sight(&map, eye, 96), sparse);
}

#[test]
fn bitmap_columns_clip_at_world_limits_without_wrapping() {
    let map = TileMap::new(0, 0, empty);
    for eye in [
        tile(i32::MIN, i32::MAX),
        tile(i32::MAX, i32::MIN),
        tile(-12, 3),
    ] {
        let mut expected = vec![];
        for x in -65i32..=65 {
            for y in -65i32..=65 {
                if x * x + y * y <= 65 * 65
                    && let (Some(x), Some(y)) = (eye.x.checked_add(x), eye.y.checked_add(y))
                {
                    expected.push(tile(x, y));
                }
            }
        }
        assert_eq!(sight(&map, eye, 65).iter().collect::<Vec<_>>(), expected);
    }
}
