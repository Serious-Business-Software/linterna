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
use fixed::{Fx, Vec2Fx};
fn main() {
    for n in [128, 512, 1024] {
        let mut ring: Vec<_> = (0..n)
            .map(|i| {
                let x = i - n / 2;
                Vec2Fx::new(Fx(x * 1024), Fx(x * x))
            })
            .collect();
        measure(&format!("{n} simple"), || {
            assert!(geom::ring_is_simple(black_box(&ring)))
        });
        measure(&format!("{n} triangulate"), || {
            geom::triangulate_simple(black_box(&ring)).unwrap()
        });
        // Pull one vertex into the interior to exercise the concave fallback.
        ring[n as usize / 2].y = Fx(16);
        measure(&format!("{n} concave"), || {
            geom::triangulate_simple(black_box(&ring)).unwrap()
        });
    }
}
