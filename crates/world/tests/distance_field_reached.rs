//! Tests for counting the reached tiles of a distance field.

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

fn area(x: i32, y: i32, width: u32, height: u32) -> TileRect {
    TileRect {
        min: tile(x, y),
        size: [width, height],
    }
}

fn counted(field: &world::DistanceField, rect: TileRect) -> usize {
    let mut total = 0;
    for y in rect.min.y..rect.min.y + rect.size[1] as i32 {
        for x in rect.min.x..rect.min.x + rect.size[0] as i32 {
            total += usize::from(field.cost(tile(x, y)).is_some());
        }
    }
    total
}

#[test]
fn reached_counts_exactly_the_tiles_with_a_cost() {
    let map = TileMap::new(3, 1, empty);
    let rect = area(0, 0, 5, 5);
    let field = distance_field(&map, &[tile(2, 2)], rect, 100);
    assert_eq!(field.reached(), 25);
    assert_eq!(field.reached(), counted(&field, rect));

    let near = distance_field(&map, &[tile(2, 2)], rect, 10);
    assert_eq!(near.reached(), 5);
    assert_eq!(near.reached(), counted(&near, rect));

    let mut split = TileMap::new(3, 1, empty);
    for y in 0..5 {
        split.set(tile(2, y), WALL);
    }
    let walled = distance_field(&split, &[tile(0, 0)], rect, 100);
    assert_eq!(walled.reached(), counted(&walled, rect));
    assert!(walled.reached() < 25);
}

#[test]
fn dense_and_sparse_searches_agree_inside_a_shared_region() {
    let mut map = TileMap::new(9, 1, empty);
    for y in 1..8 {
        map.set(tile(4, y), WALL);
    }
    map.set(tile(4, 3), Tile::EMPTY);
    let small = area(0, 0, 10, 10);
    let dense = distance_field(&map, &[tile(5, 5)], small, 200);
    let huge = area(0, 0, 2048, 2048);
    let sparse = distance_field(&map, &[tile(5, 5)], huge, 200);
    for y in 0..10 {
        for x in 0..10 {
            let at = tile(x, y);
            assert_eq!(dense.cost(at), sparse.cost(at), "cost at {at:?}");
            assert_eq!(dense.next_step(at), sparse.next_step(at), "step at {at:?}");
        }
    }
    assert_eq!(sparse.reached(), counted(&sparse, area(0, 0, 32, 32)));
}

#[test]
fn a_sparse_search_counts_the_target_and_its_reachable_neighbours() {
    let map = TileMap::new(0, 0, empty);
    let target = tile(i32::MAX, i32::MIN);
    let rect = TileRect {
        min: tile(i32::MAX - 1, i32::MIN),
        size: [u32::MAX, u32::MAX],
    };
    let field = distance_field(&map, &[target], rect, 10);
    assert_eq!(field.reached(), 3);
}
