use world::{Chunk, ChunkCoord, Tile, TileCoord, TileDrawIds, TileMap};

fn empty(_: u32, _: ChunkCoord) -> Chunk {
    Chunk::filled(Tile::EMPTY)
}

#[test]
fn tile_map_debug_reports_edit_keys_and_ignores_cached_chunks() {
    let mut map = TileMap::new(7, 23, empty);
    map.set(
        TileCoord { x: -1, y: 16 },
        Tile {
            id: 42,
            solid: true,
            opaque: false,
        },
    );
    let before = format!("{map:?}");
    assert!(before.contains("seed: 7"));
    assert!(before.contains("generator_id: 23"));
    assert!(before.contains("edit_keys: [ChunkCoord { x: -1, y: 1 }]"));
    assert!(!before.contains("tiles"));

    map.chunk(ChunkCoord { x: 15, y: -20 }).unwrap();
    assert_eq!(format!("{map:?}"), before);
}

#[test]
fn draw_id_reservations_are_copyable_and_comparable() {
    let first_tile = TileCoord { x: -1, y: 0 };
    let ids = TileDrawIds::new(first_tile, [2, 1], 100).unwrap();
    let copy = ids;
    assert_eq!(copy, ids);
    assert_ne!(copy, TileDrawIds::new(first_tile, [2, 1], 101).unwrap());
}
