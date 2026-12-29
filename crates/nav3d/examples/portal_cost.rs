//! Time navigation construction from an already-built flat triangle grid.
use fixed::{Angle, Fx, Vec3Fx};
use geom3d::TriMesh3;
use nav3d::{NavAgent3d, NavMesh3d};
use std::{hint::black_box, time::Instant};
fn main() {
    for n in [8u32, 16, 24, 32] {
        let vs = (0..(n + 1) * (n + 1))
            .map(|i| {
                Vec3Fx::new(
                    Fx::from_int((i % (n + 1)) as i32),
                    Fx::ZERO,
                    Fx::from_int((i / (n + 1)) as i32),
                )
            })
            .collect();
        let ts = (0..n * n)
            .flat_map(|i| {
                let k = i + i / n;
                [[k, k + n + 1, k + 1], [k + 1, k + n + 1, k + n + 2]]
            })
            .collect();
        let mesh = TriMesh3::build(vs, ts).unwrap();
        let a = NavAgent3d {
            radius: Fx::ratio(1, 4),
            height: Fx::ONE,
            max_step: Fx::ratio(1, 4),
            max_slope: Angle(8192),
        };
        let mut times = [0u128; 7];
        for t in &mut times {
            let s = Instant::now();
            let nav = NavMesh3d::from_trimesh(black_box(&mesh), &a, &[]).unwrap();
            *t = s.elapsed().as_nanos();
            assert_eq!(nav.polys().len(), (2 * n * n) as usize);
        }
        times.sort_unstable();
        println!("{} triangles, {} ns", 2 * n * n, times[3]);
    }
}
