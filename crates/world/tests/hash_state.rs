//! Tile coordinates and maps fold into a `StateHasher` through `HashState`.

use fixed::StateHash;
use game::StateHasher;
use world::{Chunk, ChunkCoord, Tile, TileCoord, TileMap};

fn finish(f: impl FnOnce(&mut StateHasher)) -> StateHash {
    let mut h = StateHasher::new();
    f(&mut h);
    h.finish()
}

#[test]
fn a_tile_coord_is_x_then_y() {
    let path = vec![TileCoord { x: 3, y: -4 }, TileCoord { x: 5, y: 6 }];
    let by_hand = finish(|h| {
        h.write_u32(2);
        for at in &path {
            h.write_i32(at.x);
            h.write_i32(at.y);
        }
    });
    assert_eq!(finish(|h| h.write(&path)), by_hand);
    assert_ne!(
        finish(|h| h.write(&TileCoord { x: 1, y: 2 })),
        finish(|h| h.write(&TileCoord { x: 2, y: 1 }))
    );
}

fn plain(_seed: u32, _coord: ChunkCoord) -> Chunk {
    Chunk::filled(Tile::EMPTY)
}

#[test]
fn a_map_writes_what_its_own_hash_writes() {
    let mut map = TileMap::new(7, 1, plain);
    map.set(
        TileCoord { x: 2, y: 3 },
        Tile {
            id: 1,
            solid: true,
            opaque: true,
        },
    );
    assert_eq!(
        finish(|h| h.write(&map)),
        finish(|h| TileMap::hash(&map, h))
    );
}
