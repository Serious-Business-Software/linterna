//! Tests that a distance-field scratch does not share a snapshot between maps.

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

fn area() -> TileRect {
    TileRect {
        min: tile(0, 0),
        size: [8, 8],
    }
}

#[test]
fn a_scratch_keeps_snapshots_apart_for_maps_with_the_same_revision() {
    let mut first = TileMap::new(5, 2, empty);
    first.set(tile(1, 0), WALL);
    let mut second = TileMap::new(5, 2, empty);
    second.set(tile(2, 0), WALL);
    assert_eq!(
        first.revision(),
        second.revision(),
        "both maps have one edit"
    );

    let mut scratch = DistanceScratch::default();
    let before = distance_field_with(&mut scratch, &first, &[tile(0, 0)], area(), 100);
    assert_eq!(before.cost(tile(1, 0)), None, "the first map's wall");
    assert_eq!(before.cost(tile(2, 0)), Some(40));

    let after = distance_field_with(&mut scratch, &second, &[tile(0, 0)], area(), 100);
    assert_eq!(after.cost(tile(1, 0)), Some(10), "the second map is open");
    assert_eq!(after.cost(tile(2, 0)), None, "the second map's wall");
}
