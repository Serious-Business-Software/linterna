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
    for n in [8, 64, 1024] {
        for vertical in [false, true] {
            let square = |i: i32, l, h| {
                [(l, l), (h, l), (h, h), (l, h)]
                    .map(|(x, y)| {
                        let (x, y) = if vertical {
                            (x, y + i * 16)
                        } else {
                            (x + i * 16, y)
                        };
                        Vec2Fx::new(Fx(x), Fx(y))
                    })
                    .to_vec()
            };
            let mut rings: Vec<_> = (0..n).map(|i| square(i, 0, 10)).collect();
            for i in (0..n).rev() {
                let mut hole = square(i, 2, 8);
                hole.reverse();
                rings.push(hole);
            }
            measure(&format!("holes{n}-vertical{vertical}"), || {
                let out = geom::repair(rings.clone(), 1).unwrap();
                assert_eq!(out.len(), n as usize);
                assert!(out.iter().all(|p| p.holes.len() == 1));
            });
        }
    }
}
