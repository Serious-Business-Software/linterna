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
use world::*;
fn empty() -> TileMap {
    TileMap::new(0, 1, |_, _| Chunk::filled(Tile::EMPTY)).with_chunk_cache(1024)
}
fn mixed() -> TileMap {
    TileMap::new(0, 1, |_, _| {
        let mut c = Chunk::filled(Tile::EMPTY);
        for x in 0..16 {
            for y in 0..16 {
                if (x * 3 + y * 5) % 11 == 1 {
                    c.set(
                        [x, y],
                        Tile {
                            id: 1,
                            solid: true,
                            opaque: true,
                        },
                    );
                }
            }
        }
        c
    })
}
fn main() {
    let map = empty();
    let mixed = mixed();
    let eye = TileCoord { x: 0, y: 0 };
    for n in [32, 128] {
        let area = TileRect {
            min: TileCoord {
                x: -n / 2,
                y: -n / 2,
            },
            size: [n as u32; 2],
        };
        for (kind, terrain, loudness) in [
            ("open", &map, n as u32 * 10),
            ("mixed", &mixed, n as u32 * 10),
            ("quiet", &map, 20),
        ] {
            measure(&format!("{kind}{n}"), || {
                noise_field(terrain, &[NoiseEvent { at: eye, loudness }], area, &|_| 50)
            });
        }
    }
}
