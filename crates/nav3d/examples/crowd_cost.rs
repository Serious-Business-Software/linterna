//! Median release time for one avoidance update with separated and approaching agents.
use fixed::{Fx, Vec3Fx};
use nav3d::{SteeringAgent3d, steer_crowd_3d};
use std::{hint::black_box, time::Instant};
fn main() {
    for (n, spacing) in [(256, 5), (512, 5), (1024, 5), (1024, 2), (128, 0)] {
        let agents = (0..n)
            .map(|i| SteeringAgent3d {
                pos: Vec3Fx::new(
                    Fx::from_int(i % 32 * spacing),
                    Fx::ZERO,
                    Fx::from_int(i / 32 * spacing),
                ),
                vel: if spacing == 5 {
                    Vec3Fx::ZERO
                } else if i % 2 == 0 {
                    Vec3Fx::X
                } else {
                    Vec3Fx::X.scale_sat(Fx::from_int(-1))
                },
                radius: Fx::ratio(1, 2),
                max_speed: Fx::ONE,
            })
            .collect::<Vec<_>>();
        let vel = vec![Vec3Fx::X; n as usize];
        let mut samples = [0u128; 11];
        for t in &mut samples {
            let start = Instant::now();
            black_box(steer_crowd_3d(black_box(&agents), &vel, Fx::ONE));
            *t = start.elapsed().as_nanos();
        }
        samples.sort_unstable();
        println!("{n} agents, spacing {spacing}, {} ns", samples[5]);
    }
}
