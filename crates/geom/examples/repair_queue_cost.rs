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
    for n in [8, 64, 1024, 8192] {
        let rings: Vec<_> = (0..n)
            .map(|i| {
                [(0, 0), (10, 0), (10, 10), (0, 10)]
                    .map(|(x, y)| Vec2Fx::new(Fx(i * 16 + x), Fx(y)))
                    .to_vec()
            })
            .collect();
        measure(&format!("repair{n}"), || {
            assert_eq!(
                geom::repair(black_box(rings.clone()), 1).unwrap().len(),
                n as usize
            )
        });
    }
}
