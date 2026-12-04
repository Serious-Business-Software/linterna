//! Tests for the solidity snapshot a distance-field scratch keeps between builds.

use world::{
    Chunk, ChunkCoord, DistanceScratch, Tile, TileCoord, TileMap, TileRect, distance_field_with,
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

fn rect(width: u32, height: u32) -> TileRect {
    TileRect {
        min: tile(0, 0),
        size: [width, height],
    }
}

#[test]
fn a_map_revision_changes_on_every_edit() {
    let mut map = TileMap::new(5, 2, empty);
    let before = map.revision();
    map.set(tile(1, 1), WALL);
    assert_ne!(map.revision(), before, "an edit changes the revision");
    let edited = map.revision();
    map.set(tile(2, 1), WALL);
    assert_ne!(map.revision(), edited, "the next edit changes it again");
}

#[test]
fn a_scratch_rebuilds_its_snapshot_when_the_map_changes() {
    let mut map = TileMap::new(5, 2, empty);
    let mut scratch = DistanceScratch::default();
    let area = rect(8, 8);
    let first = distance_field_with(&mut scratch, &map, &[tile(0, 0)], area, 100);
    assert_eq!(first.cost(tile(2, 0)), Some(20));

    for y in 0..8 {
        map.set(tile(2, y), WALL);
    }
    let blocked = distance_field_with(&mut scratch, &map, &[tile(0, 0)], area, 100);
    assert_eq!(blocked.cost(tile(2, 0)), None);
    assert_eq!(blocked.cost(tile(3, 0)), None);

    map.set(tile(2, 0), Tile::EMPTY);
    let reopened = distance_field_with(&mut scratch, &map, &[tile(0, 0)], area, 100);
    assert_eq!(reopened.cost(tile(2, 0)), Some(20));
}

#[test]
fn a_scratch_snapshot_belongs_to_one_map_and_area() {
    let first_map = TileMap::new(5, 2, empty);
    let mut second_map = TileMap::new(5, 2, empty);
    second_map.set(tile(1, 0), WALL);
    let mut scratch = DistanceScratch::default();
    let first = distance_field_with(&mut scratch, &first_map, &[tile(0, 0)], rect(6, 6), 100);
    assert_eq!(first.cost(tile(2, 0)), Some(20));
    let second = distance_field_with(&mut scratch, &second_map, &[tile(0, 0)], rect(6, 6), 100);
    assert_eq!(second.cost(tile(1, 0)), None, "the second map has a wall");
}
