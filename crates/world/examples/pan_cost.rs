use std::{hint::black_box, time::Instant};
fn measure<T>(label: &str, mut f: impl FnMut() -> T) {
    black_box(f());
    let mut times = [0u128; 9];
    for t in &mut times {
        let s = Instant::now();
        black_box(f());
        *t = s.elapsed().as_nanos();
    }
    times.sort_unstable();
    println!("{label} {} ns", times[4]);
}
use std::sync::atomic::{AtomicUsize, Ordering};
use world::{Chunk, ChunkCoord, Tile, TileCoord, TileMap};
static CALLS: AtomicUsize = AtomicUsize::new(0);
fn generate(_: u32, c: ChunkCoord) -> Chunk {
    CALLS.fetch_add(1, Ordering::Relaxed);
    let mut ch = Chunk::filled(Tile::EMPTY);
    for i in 0..256u32 {
        let mut tile = Tile::EMPTY;
        tile.id = ((c.x as u32).wrapping_add(i).wrapping_mul(2654435761) >> 16) as u16;
        ch.set([(i % 16) as u8, (i / 16) as u8], tile);
    }
    ch
}
fn main() {
    for dir in [1, -1] {
        measure(&format!("pan{dir}"), || {
            CALLS.store(0, Ordering::Relaxed);
            let map = TileMap::new(0, 1, generate);
            let mut sum = 0u64;
            for step in 0..96 {
                for y in 0..48 {
                    for x in 0..96 {
                        sum += map
                            .get(TileCoord {
                                x: x + dir * step * 16,
                                y,
                            })
                            .id as u64;
                    }
                }
            }
            sum
        });
        eprintln!("generated{dir} {} chunks", CALLS.load(Ordering::Relaxed));
    }
}
