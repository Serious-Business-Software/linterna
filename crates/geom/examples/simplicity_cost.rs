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
    for n in [16, 64, 128, 1024, 4096] {
        let ring: Vec<_> = (0..n)
            .map(|i| {
                let x = i - n / 2;
                Vec2Fx::new(Fx(x * 1024), Fx(x * x))
            })
            .collect();
        measure(&format!("simple{n}"), || {
            assert!(geom::ring_is_simple(black_box(&ring)))
        });
        let mut rot: Vec<_> = ring.iter().map(|p| Vec2Fx::new(p.y, p.x)).collect();
        measure(&format!("rot{n}"), || {
            assert!(geom::ring_is_simple(black_box(&rot)))
        });
        rot.swap(1, 2);
        measure(&format!("early{n}x100"), || {
            for _ in 0..100 {
                assert!(!geom::ring_is_simple(black_box(&rot)));
            }
        });
    }
}
