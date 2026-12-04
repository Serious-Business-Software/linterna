//! Tests for reading a distance field's cost and next step in one lookup.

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

fn check(field: &world::DistanceField, area: TileRect) {
    for y in area.min.y - 1..area.min.y + area.size[1] as i32 + 1 {
        for x in area.min.x - 1..area.min.x + area.size[0] as i32 + 1 {
            let at = tile(x, y);
            assert_eq!(
                field.cost_and_step(at),
                field.cost(at).map(|cost| (cost, field.next_step(at))),
                "cost and step at {at:?}"
            );
        }
    }
}

#[test]
fn a_combined_lookup_agrees_with_cost_and_next_step() {
    let mut map = TileMap::new(4, 2, empty);
    for y in 2..8 {
        map.set(tile(3, y), WALL);
    }
    map.set(tile(3, 5), Tile::EMPTY);
    let area = TileRect {
        min: tile(0, 0),
        size: [9, 9],
    };
    for (targets, max_cost) in [
        (vec![tile(0, 0)], 10_000),
        (vec![tile(8, 8)], 10_000),
        (vec![tile(0, 0), tile(8, 0)], 30),
        (vec![tile(4, 4)], 0),
    ] {
        check(&distance_field(&map, &targets, area, max_cost), area);
    }
}

#[test]
fn a_sparse_combined_lookup_agrees_too() {
    let map = TileMap::new(0, 0, empty);
    let area = TileRect {
        min: tile(0, 0),
        size: [2048, 2048],
    };
    let field = distance_field(&map, &[tile(10, 10)], area, 40);
    check(
        &field,
        TileRect {
            min: tile(0, 0),
            size: [16, 16],
        },
    );
}
