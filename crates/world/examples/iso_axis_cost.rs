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
use fixed::Fx;
use world::*;
fn main() {
    let iso = IsoGrid::new(Fx::from_int(2), Fx::ONE);
    for (n, mode) in [(256, 1), (2048, 1), (2048, -1), (4096, 0)] {
        let boxes: Vec<_> = (0..n)
            .map(|i| {
                IsoBox::tile(
                    if mode == 0 {
                        TileCoord {
                            x: i % 64,
                            y: i / 64,
                        }
                    } else {
                        TileCoord { x: i, y: i * mode }
                    },
                    Fx::ZERO,
                    Fx::ONE,
                )
            })
            .collect();
        measure(&format!("iso{n}-{mode}"), || {
            iso_depth_order(iso, black_box(&boxes))
        });
    }
}
