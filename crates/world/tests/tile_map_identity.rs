//! Pins how a map's private cache identity behaves. The identity only keys a
//! `DistanceScratch` snapshot; it never reaches saves, hashes or diffs.

use fixed::StateHash;
use game::StateHasher;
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

fn hash(map: &TileMap) -> StateHash {
    let mut hasher = StateHasher::new();
    map.hash(&mut hasher);
    hasher.finish()
}

#[test]
fn a_clone_saves_and_hashes_like_its_source_and_like_a_rebuilt_map() {
    let mut map = TileMap::new(9, 3, empty);
    map.set(tile(3, 3), WALL);
    let copy = map.clone();
    let rebuilt = TileMap::from_diff(map.diff(), 3, empty).unwrap();
    let mut fresh = TileMap::new(9, 3, empty);
    fresh.set(tile(3, 3), WALL);

    for other in [&copy, &rebuilt, &fresh] {
        assert_eq!(hash(other), hash(&map));
        assert_eq!(other.diff(), map.diff());
        assert_eq!(
            serde_json::to_string(other).unwrap(),
            serde_json::to_string(&map).unwrap()
        );
    }
}

#[test]
fn a_clone_edited_apart_from_its_source_never_reuses_its_snapshot() {
    let mut map = TileMap::new(9, 3, empty);
    let mut scratch = DistanceScratch::default();
    let open = distance_field_with(&mut scratch, &map, &[tile(0, 0)], area(), 100);
    assert_eq!(open.cost(tile(1, 0)), Some(10));

    // Both maps now have the same revision but different tiles. If a clone kept the
    // source's identity, the scratch would serve the source's stale snapshot.
    let mut copy = map.clone();
    map.set(tile(2, 0), WALL);
    copy.set(tile(1, 0), WALL);
    assert_eq!(map.revision(), copy.revision());

    let source = distance_field_with(&mut scratch, &map, &[tile(0, 0)], area(), 100);
    assert_eq!(source.cost(tile(2, 0)), None);
    assert_eq!(source.cost(tile(1, 0)), Some(10));
    let cloned = distance_field_with(&mut scratch, &copy, &[tile(0, 0)], area(), 100);
    assert_eq!(cloned.cost(tile(1, 0)), None);
    assert_eq!(cloned.cost(tile(2, 0)), Some(40));
    let again = distance_field_with(&mut scratch, &map, &[tile(0, 0)], area(), 100);
    assert_eq!(again.cost(tile(2, 0)), None);
    assert_eq!(again.cost(tile(1, 0)), Some(10));
}
