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
use world::{PathFollower, TileCoord};
fn main() {
    for n in [32, 512, 2048, 8192, 16384] {
        let tiles = (0..n).map(|x| TileCoord { x, y: 0 }).collect::<Vec<_>>();
        measure(&format!("{n} tiles"), || {
            let mut pos = tiles[0].center();
            let mut path = PathFollower::new(tiles.clone());
            while let Some(step) = path.step(pos, Fx::ONE) {
                pos = black_box(step.pos);
            }
            assert_eq!(pos, tiles[n as usize - 1].center());
            assert!(path.is_empty());
        });
    }
}
