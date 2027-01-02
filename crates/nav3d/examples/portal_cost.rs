//! Time navigation construction from an already-built flat or layered triangle grid.
use fixed::{Angle, Fx, Vec3Fx};
use geom3d::TriMesh3;
use nav3d::{NavAgent3d, NavMesh3d};
use std::{hint::black_box, time::Instant};
fn main() {
    let dump = std::env::args().any(|arg| arg == "--dump");
    for (n, layers) in [(8u32, 1), (16, 1), (24, 1), (32, 1), (16, 2), (32, 2)] {
        let stride = (n + 1) * (n + 1);
        let vs = (0..stride * layers)
            .map(|i| {
                Vec3Fx::new(
                    Fx::from_int((i % (n + 1)) as i32),
                    Fx::from_int((i / stride) as i32 * 2),
                    Fx::from_int((i % stride / (n + 1)) as i32),
                )
            })
            .collect();
        let ts = (0..n * n * layers)
            .flat_map(|i| {
                let offset = i / (n * n) * stride;
                let i = i % (n * n);
                let k = offset + i + i / n;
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
        if dump {
            println!(
                "{:?}",
                NavMesh3d::from_trimesh(&mesh, &a, &[]).unwrap().polys()
            );
            continue;
        }
        let mut times = [0u128; 7];
        for t in &mut times {
            let s = Instant::now();
            let nav = NavMesh3d::from_trimesh(black_box(&mesh), &a, &[]).unwrap();
            *t = s.elapsed().as_nanos();
            assert_eq!(nav.polys().len(), (2 * n * n * layers) as usize);
        }
        times.sort_unstable();
        println!(
            "{} {} triangles,{}",
            if layers == 1 { "flat" } else { "layered" },
            2 * n * n * layers,
            times[3]
        );
    }
}
