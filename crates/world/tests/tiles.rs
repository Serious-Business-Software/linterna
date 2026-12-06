use std::sync::atomic::{AtomicUsize, Ordering};

use world::{Chunk, ChunkCoord, Tile, TileCoord, TileMap};

const BASE: Tile = Tile {
    id: 19,
    solid: false,
    opaque: false,
};
const WALL: Tile = Tile {
    id: 1,
    solid: true,
    opaque: true,
};

fn generate(seed: u32, coord: ChunkCoord) -> Chunk {
    let tile = if seed == 7 && coord == (ChunkCoord { x: -1, y: -2 }) {
        BASE
    } else {
        Tile::EMPTY
    };
    Chunk::filled(tile)
}

#[test]
fn negative_cells_split_and_edit_independently() {
    let cell = TileCoord { x: -1, y: -17 };
    let chunk_coord = ChunkCoord { x: -1, y: -2 };
    assert_eq!(cell.split(), (chunk_coord, [15, 15]));
    assert_eq!(TileCoord::from_world_pos(cell.center()), Some(cell));

    let mut map = TileMap::new(7, 3, generate);
    assert_eq!(map.generator_id(), 3);
    assert_eq!(map.set(cell, WALL), BASE);
    assert_eq!(map.get(cell), WALL);
    assert_eq!(map.get(TileCoord { x: -2, y: -17 }), BASE);
    let mut chunk = map.chunk(chunk_coord).unwrap();
    assert_eq!(chunk.get([16, 0]), None);
    assert_eq!(chunk.set([16, 0], WALL), None);
}

static CALLS: AtomicUsize = AtomicUsize::new(0);

fn counted(_: u32, _: ChunkCoord) -> Chunk {
    CALLS.fetch_add(1, Ordering::Relaxed);
    Chunk::filled(Tile::EMPTY)
}

#[test]
fn nearby_chunks_generate_only_as_consumed() {
    let map = TileMap::new(7, 3, counted);
    assert_eq!(CALLS.load(Ordering::Relaxed), 0);
    let mut nearby = map.chunks_near(TileCoord { x: -1, y: -1 }, 1);
    assert_eq!(CALLS.load(Ordering::Relaxed), 0);
    let (first, chunk) = nearby.next().unwrap();
    assert_eq!(CALLS.load(Ordering::Relaxed), 1);
    assert_eq!(map.chunk(first), Some(chunk));
    assert_eq!(CALLS.load(Ordering::Relaxed), 1);
    let expected: Vec<_> = (-2..=0)
        .flat_map(|x| (-2..=0).map(move |y| ChunkCoord { x, y }))
        .collect();
    let actual: Vec<_> = std::iter::once(first)
        .chain(nearby.map(|(coord, _)| coord))
        .collect();
    assert_eq!(actual, expected);

    let corner = TileCoord {
        x: i32::MIN,
        y: i32::MAX,
    };
    let expected: Vec<_> = [-134217728, -134217727]
        .into_iter()
        .flat_map(|x| [134217726, 134217727].map(|y| ChunkCoord { x, y }))
        .collect();
    assert_eq!(
        map.chunks_near(corner, 1)
            .map(|(coord, _)| coord)
            .collect::<Vec<_>>(),
        expected
    );
    assert!(map.chunk(ChunkCoord { x: 134217728, y: 0 }).is_none());
    for tile in [
        corner,
        TileCoord {
            x: i32::MAX,
            y: i32::MIN,
        },
    ] {
        assert_eq!(TileCoord::from_world_pos(tile.center()), Some(tile));
    }
}
