//! A map can keep more generated chunks, so wide reads over a large world generate each chunk once.

use std::sync::atomic::{AtomicUsize, Ordering};

use world::{CHUNK_SIZE, Chunk, ChunkCoord, DEFAULT_CHUNK_CACHE, Tile, TileCoord, TileMap};

static SMALL: AtomicUsize = AtomicUsize::new(0);
static LARGE: AtomicUsize = AtomicUsize::new(0);

fn small(_: u32, coord: ChunkCoord) -> Chunk {
    SMALL.fetch_add(1, Ordering::Relaxed);
    generate(coord)
}

fn large(_: u32, coord: ChunkCoord) -> Chunk {
    LARGE.fetch_add(1, Ordering::Relaxed);
    generate(coord)
}

fn generate(coord: ChunkCoord) -> Chunk {
    Chunk::filled(Tile {
        id: (coord.x + coord.y) as u16,
        solid: false,
        opaque: false,
    })
}

/// Reads one tile from each of 100 chunks in a row, twice.
fn sweep(map: &TileMap) {
    for _ in 0..2 {
        for x in 0..100 {
            let at = TileCoord {
                x: x * CHUNK_SIZE as i32,
                y: 0,
            };
            assert_eq!(map.get(at).id, x as u16);
        }
    }
}

#[test]
fn the_default_cache_regenerates_chunks_beyond_its_capacity() {
    let map = TileMap::new(1, 1, small);
    assert_eq!(map.chunk_cache(), DEFAULT_CHUNK_CACHE);
    assert_eq!(DEFAULT_CHUNK_CACHE, 64);
    sweep(&map);
    assert!(SMALL.load(Ordering::Relaxed) > 100);
}

#[test]
fn a_larger_cache_generates_each_chunk_once_and_survives_a_clone() {
    let map = TileMap::new(1, 1, large).with_chunk_cache(4096);
    assert_eq!(map.chunk_cache(), 4096);
    sweep(&map);
    assert_eq!(LARGE.load(Ordering::Relaxed), 100);
    let copy = map.clone();
    assert_eq!(copy.chunk_cache(), 4096);
    assert_eq!(
        TileMap::new(1, 1, large).with_chunk_cache(0).chunk_cache(),
        1
    );
}

#[test]
fn overlapping_windows_generate_each_chunk_once_in_either_direction() {
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    fn counted(_: u32, c: ChunkCoord) -> Chunk {
        CALLS.fetch_add(1, Ordering::Relaxed);
        generate(c)
    }
    for dir in [-1, 1] {
        CALLS.store(0, Ordering::Relaxed);
        let map = TileMap::new(1, 1, counted).with_chunk_cache(8);
        for step in 0..96 {
            for x in 0..3 {
                let chunk = dir * step + x;
                let at = TileCoord {
                    x: chunk * CHUNK_SIZE as i32,
                    y: 0,
                };
                assert_eq!(map.get(at).id, chunk as u16);
            }
        }
        assert_eq!(CALLS.load(Ordering::Relaxed), 98);
        let map = map.with_chunk_cache(1);
        for x in [200, 201, 200] {
            map.get(TileCoord {
                x: x * CHUNK_SIZE as i32,
                y: 0,
            });
        }
        assert_eq!(CALLS.load(Ordering::Relaxed), 101);
    }
}
