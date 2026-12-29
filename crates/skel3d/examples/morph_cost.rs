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
fn main() {
    for n in [8, 64, 256] {
        let w: Vec<_> = (0..n).map(|i| Fx((i * 7369 % 65521) - 32000)).collect();
        for (case, weights) in [
            ("mixed", w),
            ("zero", vec![Fx::ZERO; n as usize]),
            ("ascending", (0..n).map(Fx).collect()),
        ] {
            measure(&format!("morph{n}-{case}-x1000"), || {
                for _ in 0..1000 {
                    black_box(skel3d::select_top_8_morphs(black_box(&weights)));
                }
            });
        }
    }
}
