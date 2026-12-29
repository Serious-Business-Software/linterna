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
use nav::{SteeringAgent, avoid, separation};
fn main() {
    for n in [64, 4096] {
        let agents = (0..n)
            .map(|i| SteeringAgent {
                position: Vec2Fx::new(Fx::from_int(i % 64), Fx::from_int(i / 64)),
                velocity: Vec2Fx::ZERO,
                radius: Fx::ONE,
            })
            .collect::<Vec<_>>();
        let v = Vec2Fx::new(Fx::ONE, Fx::ONE);
        measure(&format!("{n} separation"), || {
            for _ in 0..100 {
                black_box(separation(v, black_box(&agents), Fx::from_int(4), Fx::ONE));
            }
        });
        measure(&format!("{n} avoid"), || {
            for _ in 0..100 {
                black_box(avoid(
                    v,
                    v,
                    black_box(&agents),
                    Fx::ONE,
                    Fx::from_int(2),
                    Fx::ONE,
                ));
            }
        });
    }
}
