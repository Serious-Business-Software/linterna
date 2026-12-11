//! Test 12, part a (shapes and maps contract, fixed rule 11): a based tile map looks up edits,
//! then the base, then the generator; it saves by base reference under version 2 and hashes
//! under `WOR2`; unbased maps are unchanged. Part b, `shape_base.rs`, covers shape bases.

use game::{HashState, StateHasher};
use std::collections::BTreeMap;
use std::sync::Arc;
use world::*;

fn generated(_: u32, coord: ChunkCoord) -> Chunk {
    // Solid floor below y = 0, empty above, so base and generator chunks differ.
    let tile = Tile {
        id: 1,
        solid: coord.y < 0,
        opaque: false,
    };
    Chunk::filled(tile)
}

fn imported(id: u16) -> Chunk {
    Chunk::filled(Tile {
        id,
        solid: true,
        opaque: true,
    })
}

fn base(ids: &[(i32, i32, u16)]) -> Arc<TileBase> {
    let chunks: BTreeMap<_, _> = ids
        .iter()
        .map(|&(x, y, id)| (ChunkCoord { x, y }, imported(id)))
        .collect();
    Arc::new(TileBase::new(chunks).unwrap())
}

fn hash(map: &TileMap) -> fixed::StateHash {
    let mut h = StateHasher::new();
    HashState::hash(map, &mut h);
    h.finish()
}

fn t(x: i32, y: i32) -> TileCoord {
    TileCoord { x, y }
}

#[test]
fn based_tile_maps_save_by_content_hash() {
    let town = base(&[(0, 0, 7), (1, 0, 8)]);
    assert_eq!(town.byte_len(), 12 + 2 * 4 * (2 + 256));
    assert_eq!(*town, *base(&[(1, 0, 8), (0, 0, 7)]));
    assert_ne!(
        town.content_hash(),
        base(&[(0, 0, 7), (1, 0, 9)]).content_hash()
    );
    assert_eq!(TileBase::new(BTreeMap::new()).unwrap().byte_len(), 12);

    // Lookups go edits, then base, then generator.
    let mut map = TileMap::new(5, 3, generated)
        .with_base(Arc::clone(&town))
        .unwrap();
    assert!(map.base().is_some());
    assert_eq!(map.get(t(3, 3)).id, 7);
    assert_eq!(map.get(t(20, 3)).id, 8);
    assert_eq!(
        map.get(t(40, 3)),
        Tile {
            id: 1,
            solid: false,
            opaque: false
        }
    );
    assert_eq!(
        map.get(t(3, -3)),
        Tile {
            id: 1,
            solid: true,
            opaque: false
        }
    );
    assert_eq!(map.chunk(ChunkCoord { x: 1, y: 0 }), Some(imported(8)));
    map.set(t(3, 3), Tile::EMPTY);
    map.set(
        t(40, 3),
        Tile {
            id: 9,
            solid: true,
            opaque: false,
        },
    );
    assert_eq!(map.get(t(3, 3)), Tile::EMPTY);
    assert_eq!(map.get(t(4, 3)).id, 7);
    // Setting a tile back to the base's value drops the edit.
    map.set(
        t(3, 3),
        Tile {
            id: 7,
            solid: true,
            opaque: true,
        },
    );

    // The based save holds the reference and the edits only.
    let saved = map.based_diff().unwrap();
    assert_eq!((saved.version, saved.seed, saved.generator_id), (2, 5, 3));
    assert_eq!(
        (saved.base.hash, saved.base.len),
        (town.content_hash(), town.byte_len())
    );
    assert_eq!(
        saved.chunks.iter().map(|c| c.coord).collect::<Vec<_>>(),
        [ChunkCoord { x: 2, y: 0 }]
    );
    let json = serde_json::to_value(&map).unwrap();
    assert_eq!(json["version"], 2);
    let back: TileMapDiffV2 = serde_json::from_value(json).unwrap();
    let loaded = TileMap::from_based_diff(back.clone(), Arc::clone(&town), 3, generated).unwrap();
    assert_eq!(loaded.based_diff(), map.based_diff());
    assert_eq!(hash(&loaded), hash(&map));
    for at in [t(3, 3), t(20, 3), t(40, 3), t(3, -3)] {
        assert_eq!(loaded.get(at), map.get(at));
    }

    // Wrong bases, versions and generators are refused.
    let other = base(&[(0, 0, 7)]);
    assert_eq!(
        TileMap::from_based_diff(back.clone(), other, 3, generated).unwrap_err(),
        DiffError::BaseMismatch
    );
    let mut wrong = back.clone();
    wrong.version = 1;
    assert_eq!(
        TileMap::from_based_diff(wrong, Arc::clone(&town), 3, generated).unwrap_err(),
        DiffError::UnsupportedVersion(1)
    );
    assert_eq!(
        TileMap::from_based_diff(back, Arc::clone(&town), 4, generated).unwrap_err(),
        DiffError::GeneratorMismatch
    );
    let mut edited = TileMap::new(5, 3, generated);
    edited.set(t(0, 0), Tile::EMPTY);
    assert_eq!(
        edited.with_base(Arc::clone(&town)).unwrap_err(),
        DiffError::BaseMismatch
    );

    // `diff()` writes the base out, so the save loads unbased to identical tiles.
    let full = map.diff();
    assert_eq!(full.version, 1);
    let unbased = TileMap::from_diff(full, 3, generated).unwrap();
    assert!(unbased.base().is_none() && unbased.based_diff().is_none());
    for x in (-20..60).step_by(3) {
        for y in [-3, 3, 20] {
            assert_eq!(unbased.get(t(x, y)), map.get(t(x, y)), "{x}, {y}");
        }
    }

    // `WOR2` hashing: the base reference comes first, so equal tiles on different bases differ,
    // and an unbased map with the same tiles hashes under `WOR1`.
    assert_ne!(hash(&unbased), hash(&map));
    let mut expected = StateHasher::new();
    expected.write_u32(u32::from_be_bytes(*b"WOR2"));
    expected.write_u32(town.content_hash().a);
    expected.write_u32(town.content_hash().b);
    expected.write(&town.byte_len());
    expected.write_u32(5);
    expected.write_u32(3);
    expected.write(&0u64);
    let empty = TileMap::new(5, 3, generated)
        .with_base(Arc::clone(&town))
        .unwrap();
    assert_eq!(hash(&empty), expected.finish());
    let mut plain = StateHasher::new();
    plain.write_u32(u32::from_be_bytes(*b"WOR1"));
    plain.write_u32(5);
    plain.write_u32(3);
    plain.write(&0u64);
    assert_eq!(hash(&TileMap::new(5, 3, generated)), plain.finish());

    // Too many base chunks.
    let many: BTreeMap<_, _> = (0..=MAX_BASE_CHUNKS as i32)
        .map(|x| (ChunkCoord { x, y: 0 }, imported(1)))
        .collect();
    assert_eq!(
        TileBase::new(many).unwrap_err(),
        DiffError::TooManyBaseChunks
    );
}
