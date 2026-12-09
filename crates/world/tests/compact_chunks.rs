//! Tests that saved chunks are written as compact runs and that older tile-by-tile saves
//! still load.

use fixed::StateHash;
use game::StateHasher;
use serde_json::json;
use world::{Chunk, ChunkCoord, Tile, TileCoord, TileMap, TileMapDiff};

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
const GLASS: Tile = Tile {
    id: 300,
    solid: true,
    opaque: false,
};

fn rock(_: u32, _: ChunkCoord) -> Chunk {
    Chunk::filled(WALL)
}

fn hash(map: &TileMap) -> StateHash {
    let mut hasher = StateHasher::new();
    map.hash(&mut hasher);
    hasher.finish()
}

fn cave() -> TileMap {
    let mut map = TileMap::new(3, 8, rock);
    for x in 1..40 {
        for y in 1..20 {
            if (x * 5 + y * 3) % 7 != 0 {
                map.set(TileCoord { x, y }, FLOOR);
            }
        }
    }
    map.set(TileCoord { x: 2, y: 2 }, GLASS);
    map
}

#[test]
fn chunks_are_saved_as_runs_and_load_back_exactly() {
    let map = cave();
    let text = serde_json::to_string(&map).unwrap();
    let wordy: usize = map
        .diff()
        .chunks
        .iter()
        .map(|change| {
            256 * serde_json::to_string(&change.chunk.get([0, 0]))
                .unwrap()
                .len()
        })
        .sum();
    assert!(
        text.len() * 4 < wordy,
        "{} bytes is not much smaller than {wordy}",
        text.len()
    );
    let value: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(value["version"], json!(1));
    assert!(value["chunks"][0]["chunk"]["runs"].is_array());

    let diff: TileMapDiff = serde_json::from_str(&text).unwrap();
    assert_eq!(diff, map.diff());
    let restored = TileMap::from_diff(diff, 8, rock).unwrap();
    assert_eq!(hash(&restored), hash(&map));
}

#[test]
fn a_filled_chunk_is_one_run() {
    let value = serde_json::to_value(Chunk::filled(GLASS)).unwrap();
    assert_eq!(value, json!({ "runs": [[256, 300, 1]] }));
    let back: Chunk = serde_json::from_value(value).unwrap();
    assert_eq!(back, Chunk::filled(GLASS));
}

#[test]
fn tile_by_tile_chunks_from_older_saves_still_load() {
    let mut chunk = Chunk::filled(FLOOR);
    chunk.set([3, 1], WALL);
    let row = |y: usize| {
        (0..16)
            .map(|x| {
                let tile = if (x, y) == (3, 1) { WALL } else { FLOOR };
                json!({ "id": tile.id, "solid": tile.solid, "opaque": tile.opaque })
            })
            .collect::<Vec<_>>()
    };
    let legacy = json!({ "tiles": (0..16).map(row).collect::<Vec<_>>() });
    let loaded: Chunk = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(loaded, chunk);

    let diff: TileMapDiff = serde_json::from_value(json!({
        "seed": 3,
        "generator_id": 8,
        "chunks": [{ "coord": { "x": 0, "y": 0 }, "chunk": legacy }],
    }))
    .unwrap();
    let map = TileMap::from_diff(diff, 8, rock).unwrap();
    assert_eq!(map.get(TileCoord { x: 3, y: 1 }), WALL);
    assert_eq!(map.get(TileCoord { x: 4, y: 1 }), FLOOR);
}

#[test]
fn bad_runs_are_refused() {
    for runs in [
        json!([[255, 1, 3]]),
        json!([[200, 1, 3], [57, 2, 0]]),
        json!([[0, 1, 3], [256, 1, 3]]),
        json!([[256, 1, 4]]),
        json!([]),
    ] {
        let result = serde_json::from_value::<Chunk>(json!({ "runs": runs.clone() }));
        assert!(result.is_err(), "{runs} should be refused");
    }
}
