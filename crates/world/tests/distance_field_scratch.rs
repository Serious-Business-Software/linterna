//! Tests for building distance fields through reusable scratch storage.

use world::{
    Chunk, ChunkCoord, DistanceScratch, Tile, TileCoord, TileMap, TileRect, distance_field,
    distance_field_with,
};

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

fn walled_map() -> TileMap {
    let mut map = TileMap::new(7, 1, empty);
    for y in 2..12 {
        map.set(tile(5, y), WALL);
    }
    for x in 0..9 {
        map.set(tile(x, 9), WALL);
    }
    map.set(tile(2, 3), WALL);
    map
}

fn assert_same(field: &world::DistanceField, reference: &world::DistanceField, area: TileRect) {
    for y in area.min.y - 2..area.min.y + area.size[1] as i32 + 2 {
        for x in area.min.x - 2..area.min.x + area.size[0] as i32 + 2 {
            let at = tile(x, y);
            assert_eq!(field.cost(at), reference.cost(at), "cost at {at:?}");
            assert_eq!(
                field.next_step(at),
                reference.next_step(at),
                "step at {at:?}"
            );
        }
    }
}

#[test]
fn scratch_builds_match_the_direct_build() {
    let map = walled_map();
    let mut scratch = DistanceScratch::default();
    for (targets, rect, max_cost) in [
        (vec![tile(0, 0)], area(0, 0, 14, 14), 10_000),
        (vec![tile(0, 0), tile(12, 12)], area(0, 0, 14, 14), 10_000),
        (vec![tile(12, 12)], area(1, 1, 9, 9), 60),
        (vec![tile(3, 0)], area(-4, -4, 20, 20), u32::MAX),
        (vec![tile(9, 1)], area(0, 0, 4, 4), 10_000),
    ] {
        let reference = distance_field(&map, &targets, rect, max_cost);
        let field = distance_field_with(&mut scratch, &map, &targets, rect, max_cost);
        assert_same(&field, &reference, rect);
    }
}

#[test]
fn a_reused_scratch_does_not_leak_earlier_fields() {
    let map = walled_map();
    let mut scratch = DistanceScratch::default();
    let rect = area(0, 0, 14, 14);
    let first = distance_field_with(&mut scratch, &map, &[tile(0, 0)], rect, 10_000);
    assert_eq!(first.cost(tile(0, 0)), Some(0));
    let second = distance_field_with(&mut scratch, &map, &[tile(13, 0)], rect, 10_000);
    assert_eq!(second.cost(tile(13, 0)), Some(0));
    assert_same(
        &first,
        &distance_field(&map, &[tile(0, 0)], rect, 10_000),
        rect,
    );
    assert_same(
        &second,
        &distance_field(&map, &[tile(13, 0)], rect, 10_000),
        rect,
    );
}

#[test]
fn a_wide_area_reuses_the_scratch_after_a_small_one() {
    let map = walled_map();
    let mut scratch = DistanceScratch::default();
    let small = distance_field_with(&mut scratch, &map, &[tile(1, 1)], area(0, 0, 3, 3), 10_000);
    assert_same(
        &small,
        &distance_field(&map, &[tile(1, 1)], area(0, 0, 3, 3), 10_000),
        area(0, 0, 3, 3),
    );
    let rect = area(0, 0, 16, 16);
    let wide = distance_field_with(&mut scratch, &map, &[tile(15, 15)], rect, 10_000);
    assert_same(
        &wide,
        &distance_field(&map, &[tile(15, 15)], rect, 10_000),
        rect,
    );
}
