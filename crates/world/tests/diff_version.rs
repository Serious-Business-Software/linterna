use serde_json::json;
use world::{Chunk, ChunkCoord, DiffError, Tile, TileMap, TileMapDiff};

fn empty(_: u32, _: ChunkCoord) -> Chunk {
    Chunk::filled(Tile::EMPTY)
}

#[test]
fn new_diffs_serialize_the_current_version() {
    let map = TileMap::new(7, 23, empty);
    let saved = serde_json::to_value(&map).unwrap();
    assert_eq!(saved["version"], json!(1));
    let diff = serde_json::from_value(saved).unwrap();
    assert_eq!(
        TileMap::from_diff(diff, 23, empty).unwrap().diff(),
        map.diff()
    );
}

#[test]
fn unknown_diff_versions_are_rejected_at_load() {
    for version in [0, 2, u32::MAX] {
        let diff: TileMapDiff = serde_json::from_value(json!({
            "version": version,
            "seed": 7,
            "generator_id": 23,
            "chunks": [],
        }))
        .unwrap();
        assert_eq!(
            TileMap::from_diff(diff, 23, empty).unwrap_err(),
            DiffError::UnsupportedVersion(version)
        );
    }
}

#[test]
fn unversioned_diffs_still_load() {
    let diff = serde_json::from_value(json!({
        "seed": 7,
        "generator_id": 23,
        "chunks": [],
    }))
    .unwrap();
    let restored = TileMap::from_diff(diff, 23, empty).unwrap();
    assert_eq!(restored.diff(), TileMap::new(7, 23, empty).diff());
}
