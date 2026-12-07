//! Tests building a map from a whole grid of tiles.

use fixed::StateHash;
use game::StateHasher;
use world::{Chunk, ChunkCoord, Tile, TileCoord, TileMap};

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

fn rock(_: u32, _: ChunkCoord) -> Chunk {
    Chunk::filled(WALL)
}

fn hash(map: &TileMap) -> StateHash {
    let mut hasher = StateHasher::new();
    map.hash(&mut hasher);
    hasher.finish()
}

fn grid(width: i32, height: i32) -> Vec<Tile> {
    (0..height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .map(|(x, y)| {
            if (x * 7 + y * 3) % 5 == 0 {
                WALL
            } else {
                FLOOR
            }
        })
        .collect()
}

#[test]
fn a_grid_fills_rows_from_the_origin_and_the_generator_fills_the_rest() {
    let tiles = grid(20, 18);
    let map = TileMap::from_grid(4, 9, rock, 20, &tiles);
    for y in 0..18 {
        for x in 0..20 {
            let at = TileCoord { x, y };
            assert_eq!(map.get(at), tiles[(y * 20 + x) as usize], "{at:?}");
        }
    }
    assert_eq!(map.get(TileCoord { x: 20, y: 0 }), WALL);
    assert_eq!(map.get(TileCoord { x: -1, y: 5 }), WALL);
    assert_eq!(map.get(TileCoord { x: 0, y: 18 }), WALL);
    assert_eq!(map.generator_id(), 9);
}

#[test]
fn a_grid_saves_and_hashes_like_the_same_tiles_set_one_by_one() {
    let tiles = grid(33, 17);
    let map = TileMap::from_grid(4, 9, rock, 33, &tiles);
    let mut by_hand = TileMap::new(4, 9, rock);
    for (i, &tile) in tiles.iter().enumerate() {
        let at = TileCoord {
            x: i as i32 % 33,
            y: i as i32 / 33,
        };
        by_hand.set(at, tile);
    }
    assert_eq!(hash(&map), hash(&by_hand));
    assert_eq!(map.diff(), by_hand.diff());
    let restored = TileMap::from_diff(map.diff(), 9, rock).unwrap();
    assert_eq!(hash(&restored), hash(&map));
}

#[test]
fn an_empty_grid_is_the_generated_map() {
    let map = TileMap::from_grid(4, 9, rock, 5, &[]);
    assert!(map.diff().chunks.is_empty());
}

#[test]
#[should_panic(expected = "whole rows")]
fn a_ragged_grid_is_refused() {
    TileMap::from_grid(4, 9, rock, 5, &[FLOOR; 7]);
}
