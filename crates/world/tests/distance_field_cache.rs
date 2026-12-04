//! Tests for the bounded cache of distance fields.

use world::{
    Chunk, ChunkCoord, DistanceFieldCache, FIELD_RETENTION_TICKS, MAX_CACHED_FIELDS, Tile,
    TileCoord, TileMap, TileRect,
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
        size: [16, 16],
    }
}

#[test]
fn a_cached_field_survives_a_tick_that_does_not_use_it() {
    let map = TileMap::new(1, 0, empty);
    let mut cache = DistanceFieldCache::new();
    let _ = cache.field(&map, area(), tile(0, 0));
    cache.finish_tick();
    let _ = cache.field(&map, area(), tile(0, 0));
    assert_eq!(cache.builds(), 1, "the field is reused across a tick");
    assert_eq!(cache.len(), 1);
    assert!(!cache.is_empty());
}

#[test]
fn a_field_unused_for_long_enough_is_dropped() {
    let map = TileMap::new(1, 0, empty);
    let mut cache = DistanceFieldCache::new();
    let _ = cache.field(&map, area(), tile(0, 0));
    for _ in 0..=FIELD_RETENTION_TICKS {
        cache.finish_tick();
        let _ = cache.field(&map, area(), tile(15, 15));
    }
    assert_eq!(cache.builds(), 2, "the second target built one field");
    let _ = cache.field(&map, area(), tile(0, 0));
    assert_eq!(cache.builds(), 3, "the old field was dropped and rebuilt");
}

#[test]
fn the_cache_keeps_at_most_its_limit() {
    let map = TileMap::new(1, 0, empty);
    let mut cache = DistanceFieldCache::new();
    for index in 0..MAX_CACHED_FIELDS + 8 {
        let at = tile(index as i32 % 16, index as i32 / 16);
        let _ = cache.field(&map, area(), at);
    }
    cache.finish_tick();
    assert_eq!(cache.len(), MAX_CACHED_FIELDS);
}

#[test]
fn invalidate_forces_a_rebuild_that_sees_map_edits() {
    let mut map = TileMap::new(1, 0, empty);
    let mut cache = DistanceFieldCache::new();
    assert_eq!(
        cache.field(&map, area(), tile(0, 0)).cost(tile(1, 0)),
        Some(10)
    );
    assert_eq!(cache.builds(), 1);

    map.set(tile(1, 0), WALL);
    cache.invalidate();
    assert!(cache.is_empty());
    assert_eq!(cache.field(&map, area(), tile(0, 0)).cost(tile(1, 0)), None);
    assert_eq!(cache.builds(), 2);
}
