use fixed::StateHash;
use game::StateHasher;
use world::{Chunk, ChunkChange, ChunkCoord, DiffError, Tile, TileCoord, TileMap, TileMapDiff};

const LEFT: TileCoord = TileCoord { x: -1, y: 0 };
const RIGHT: TileCoord = TileCoord { x: 16, y: 0 };
const WALL: Tile = Tile {
    id: 1,
    solid: true,
    opaque: true,
};
const BASE: Tile = Tile {
    id: 7,
    solid: false,
    opaque: false,
};

fn generate(seed: u32, coord: ChunkCoord) -> Chunk {
    Chunk::filled(if seed == 7 && coord.x == -1 {
        BASE
    } else {
        Tile::EMPTY
    })
}

fn hash(map: &TileMap) -> StateHash {
    let mut hasher = StateHasher::new();
    map.hash(&mut hasher);
    hasher.finish()
}

fn edits() -> TileMap {
    let mut map = TileMap::new(7, 1, generate);
    map.set(LEFT, WALL);
    map.set(RIGHT, WALL);
    map
}

#[test]
fn reads_and_edit_order_do_not_change_saved_state() {
    let mut warm = TileMap::new(7, 1, generate);
    for x in -34..=34 {
        warm.chunk(ChunkCoord { x, y: 0 }).unwrap();
    }
    warm.set(RIGHT, WALL);
    warm.set(LEFT, WALL);
    let cold = edits();
    assert_eq!(hash(&warm), hash(&cold));
    let bytes = serde_json::to_vec(&cold.diff()).unwrap();
    assert_eq!(serde_json::to_vec(&warm.diff()).unwrap(), bytes);
    assert_eq!(
        cold.diff()
            .chunks
            .iter()
            .map(|edit| edit.coord)
            .collect::<Vec<_>>(),
        [ChunkCoord { x: -1, y: 0 }, ChunkCoord { x: 1, y: 0 }]
    );
    let diff: TileMapDiff = serde_json::from_slice(&bytes).unwrap();
    let restored = TileMap::from_diff(diff, 1, generate).unwrap();
    assert_eq!(serde_json::to_vec(&restored).unwrap(), bytes);
    assert_eq!(restored.get(LEFT), WALL);
    assert_eq!(restored.get(RIGHT), WALL);
    assert_eq!(hash(&restored), hash(&cold));

    warm.set(LEFT, BASE);
    warm.set(RIGHT, Tile::EMPTY);
    assert!(warm.diff().chunks.is_empty());
    let fresh = TileMap::new(7, 1, generate);
    assert_eq!(hash(&warm), hash(&fresh));
    assert_ne!(hash(&fresh), hash(&TileMap::new(8, 1, generate)));
    assert_ne!(hash(&fresh), hash(&TileMap::new(7, 2, generate)));
    for tile in [
        Tile {
            solid: false,
            ..WALL
        },
        Tile {
            opaque: false,
            ..WALL
        },
    ] {
        let mut changed = cold.clone();
        changed.set(LEFT, tile);
        assert_ne!(hash(&changed), hash(&cold));
    }
}

#[test]
fn restore_validates_and_canonicalizes() {
    let original = edits();
    let canonical = original.diff();
    let mut unsorted = canonical.clone();
    unsorted.chunks.reverse();
    let equivalent = ChunkChange {
        coord: ChunkCoord { x: 0, y: 0 },
        chunk: Chunk::filled(Tile::EMPTY),
    };
    unsorted.chunks.push(equivalent.clone());
    let restored = TileMap::from_diff(unsorted.clone(), 1, generate).unwrap();
    assert_eq!(restored.diff(), canonical);

    assert_eq!(
        TileMap::from_diff(canonical.clone(), 2, generate).err(),
        Some(DiffError::GeneratorMismatch)
    );
    unsorted.chunks.push(equivalent.clone());
    assert_eq!(
        TileMap::from_diff(unsorted, 1, generate).err(),
        Some(DiffError::DuplicateChunk(equivalent.coord))
    );
    let invalid = ChunkCoord { x: 134217728, y: 0 };
    let mut out_of_range = canonical;
    out_of_range.chunks.push(ChunkChange {
        coord: invalid,
        ..equivalent
    });
    assert_eq!(
        TileMap::from_diff(out_of_range, 1, generate).err(),
        Some(DiffError::InvalidChunk(invalid))
    );

    let original_hash = hash(&original);
    let mut clone = original.clone();
    clone.set(LEFT, BASE);
    assert_eq!(clone.get(LEFT), BASE);
    assert_eq!(original.get(LEFT), WALL);
    assert_eq!(original.get(RIGHT), WALL);
    assert_eq!(hash(&original), original_hash);
}
