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
use fixed::{Fx, Vec3Fx};
use nav3d::{SteeringAgent3d, steer_crowd_3d};
fn main() {
    for (w, h) in [(1, 2048), (2048, 1), (64, 64)] {
        let agents: Vec<_> = (0..w * h)
            .map(|i| SteeringAgent3d {
                pos: Vec3Fx::new(Fx::from_int(i % w * 5), Fx::ZERO, Fx::from_int(i / w * 5)),
                vel: Vec3Fx::ZERO,
                radius: Fx::ratio(1, 2),
                max_speed: Fx::ONE,
            })
            .collect();
        let desired = vec![Vec3Fx::X; agents.len()];
        measure(&format!("crowd-{w}-{h}"), || {
            steer_crowd_3d(black_box(&agents), &desired, Fx::ONE)
        });
    }
}
