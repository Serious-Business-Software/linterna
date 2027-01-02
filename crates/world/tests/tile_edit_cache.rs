use std::sync::atomic::{AtomicUsize, Ordering};
use world::{Chunk, Tile, TileCoord, TileMap};

#[test]
fn repeated_edit_does_not_regenerate_evicted_base() {
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    let mut map = TileMap::new(0, 0, |_, _| {
        CALLS.fetch_add(1, Ordering::Relaxed);
        Chunk::filled(Tile::EMPTY)
    })
    .with_chunk_cache(1);
    let a = TileCoord { x: -2, y: 0 };
    let b = TileCoord { x: -1, y: 0 };
    let far = TileCoord { x: 64, y: 0 };
    let wall = Tile {
        id: 5,
        solid: true,
        opaque: false,
    };
    assert_eq!(map.set(a, wall), Tile::EMPTY);
    map.get(far);
    assert_eq!(map.set(a, wall), wall);
    assert_eq!(CALLS.load(Ordering::Relaxed), 2);
    assert_eq!(map.set(b, wall), Tile::EMPTY);
    assert_eq!(map.set(a, Tile::EMPTY), wall);
    assert_eq!(map.get(b), wall);
    assert_eq!(map.set(b, Tile::EMPTY), wall);
    assert_eq!(map.revision(), 5);
    // Undoing the last edit must drop the overlay, so the next read after
    // eviction goes to the generator again.
    map.get(far);
    let before = CALLS.load(Ordering::Relaxed);
    assert_eq!(map.get(b), Tile::EMPTY);
    assert_eq!(CALLS.load(Ordering::Relaxed), before + 1);
}
