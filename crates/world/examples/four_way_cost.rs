use std::{hint::black_box, time::Instant};
fn measure<T>(label: &str, mut f: impl FnMut() -> T) {
    black_box(f());
    let mut times = [0u128; 9];
    for t in &mut times {
        let s = Instant::now();
        for _ in 0..20 {
            black_box(f());
        }
        *t = s.elapsed().as_nanos() / 20;
    }
    times.sort_unstable();
    println!("{label} {} ns", times[4]);
}
use world::{Chunk, PathLimits, PathMoves, Tile, TileCoord, TileMap, find_path_with};
fn main() {
    let map = TileMap::new(0, 1, |_, _| Chunk::filled(Tile::EMPTY)).with_chunk_cache(512);
    for moves in [PathMoves::Four, PathMoves::Eight] {
        for n in [128, 1024] {
            measure(&format!("path-{moves:?}-{n}"), || {
                find_path_with(
                    &map,
                    TileCoord { x: 0, y: 0 },
                    TileCoord { x: n, y: 0 },
                    PathLimits { max_nodes: 2048 },
                    moves,
                )
                .unwrap()
            });
        }
    }
}
