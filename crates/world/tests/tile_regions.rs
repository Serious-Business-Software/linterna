//! Tests flood fills and connected regions over a rectangle of a map.

use world::{Chunk, ChunkCoord, Tile, TileCoord, TileMap, TileRect};

const WALL: Tile = Tile {
    id: 1,
    solid: true,
    opaque: true,
};
const FLOOR: Tile = Tile {
    id: 2,
    solid: false,
    opaque: false,
};

fn rock(_: u32, _: ChunkCoord) -> Chunk {
    Chunk::filled(WALL)
}

fn open(_: u32, _: ChunkCoord) -> Chunk {
    Chunk::filled(FLOOR)
}

fn tile(x: i32, y: i32) -> TileCoord {
    TileCoord { x, y }
}

/// `.` is floor, `#` is rock; rows are y from 0.
fn map(rows: &[&str]) -> TileMap {
    let width = rows[0].len() as u32;
    let tiles: Vec<Tile> = rows
        .iter()
        .flat_map(|row| row.chars())
        .map(|c| if c == '.' { FLOOR } else { WALL })
        .collect();
    TileMap::from_grid(1, 1, rock, width, &tiles)
}

fn area(w: u32, h: u32) -> TileRect {
    TileRect {
        min: tile(0, 0),
        size: [w, h],
    }
}

const CAVE: [&str; 5] = [
    "#######", //
    "#..#..#", //
    "#.##..#", //
    "#...#.#", //
    "#######",
];

#[test]
fn reachable_counts_four_way_steps_and_skips_diagonals_and_rock() {
    let map = map(&CAVE);
    let field = map.reachable(tile(1, 1), area(7, 5));
    assert_eq!(field.steps(tile(1, 1)), Some(0));
    assert_eq!(field.steps(tile(2, 1)), Some(1));
    assert_eq!(field.steps(tile(3, 3)), Some(4));
    assert_eq!(field.steps(tile(3, 1)), None, "rock");
    assert_eq!(field.steps(tile(4, 1)), None, "another pocket");
    assert_eq!(field.steps(tile(4, 2)), None, "only a diagonal touches it");
    assert_eq!(field.steps(tile(9, 9)), None, "outside the area");
    assert_eq!(field.len(), 6);
    let reached: Vec<_> = field.reached().collect();
    assert_eq!(reached.first(), Some(&(tile(1, 1), 0)));
    assert_eq!(reached.last(), Some(&(tile(3, 3), 4)));
    assert!(
        reached
            .windows(2)
            .all(|w| (w[0].0.y, w[0].0.x) < (w[1].0.y, w[1].0.x)),
        "row by row"
    );
}

#[test]
fn reachable_from_rock_or_outside_reaches_nothing() {
    let map = map(&CAVE);
    assert!(map.reachable(tile(0, 0), area(7, 5)).is_empty());
    assert!(map.reachable(tile(1, 1), area(1, 1)).is_empty());
}

#[test]
fn reachable_stays_inside_the_area_on_an_open_map() {
    let map = TileMap::new(1, 1, open);
    let area = TileRect {
        min: tile(-2, -2),
        size: [4, 3],
    };
    let field = map.reachable(tile(1, 0), area);
    assert_eq!(field.len(), 12);
    assert_eq!(field.steps(tile(-2, -2)), Some(5));
    assert_eq!(field.steps(tile(2, 0)), None);
}

#[test]
fn regions_list_each_open_pocket_in_row_order() {
    let map = map(&CAVE);
    let regions = map.regions(area(7, 5));
    assert_eq!(regions.len(), 2);
    assert_eq!(
        regions[0],
        vec![
            tile(1, 1),
            tile(2, 1),
            tile(1, 2),
            tile(1, 3),
            tile(2, 3),
            tile(3, 3)
        ]
    );
    assert_eq!(regions[1][0], tile(4, 1));
    assert_eq!(regions[1].len(), 5);
    assert!(map.regions(area(1, 1)).is_empty());
}

#[test]
fn clipped_chunk_reads_match_individual_tiles_across_edits_and_world_edges() {
    let mut map = TileMap::from_grid(0, 1, open, 19, &[WALL; 19 * 18]).with_chunk_cache(1);
    for p in [
        tile(-16, -16),
        tile(-1, 17),
        tile(19, 1),
        tile(i32::MAX, i32::MAX),
    ] {
        map.set(p, WALL);
    }
    map.set(tile(16, 16), FLOOR);
    for min in [
        tile(-19, -17),
        tile(i32::MAX - 18, i32::MAX - 19),
        tile(i32::MIN, i32::MIN),
    ] {
        let rect = TileRect {
            min,
            size: [43, 39],
        };
        let mut expected = vec![];
        for dy in 0..39 {
            for dx in 0..43 {
                if let (Some(x), Some(y)) = (min.x.checked_add(dx), min.y.checked_add(dy)) {
                    let p = tile(x, y);
                    if !map.get(p).solid {
                        expected.push(p);
                    }
                }
            }
        }
        let mut actual: Vec<_> = map.regions(rect).into_iter().flatten().collect();
        actual.sort_by_key(|p| (p.y, p.x));
        assert_eq!(actual, expected);
    }
    assert!(map.regions(area(0, u32::MAX)).is_empty());
}

#[test]
fn fill_generates_each_intersected_chunk_once_with_a_one_chunk_cache() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    let map = TileMap::new(0, 1, |_, _| {
        CALLS.fetch_add(1, Ordering::Relaxed);
        Chunk::filled(FLOOR)
    })
    .with_chunk_cache(1);
    assert_eq!(map.reachable(tile(0, 0), area(33, 17)).len(), 33 * 17);
    assert_eq!(CALLS.load(Ordering::Relaxed), 6);
}
