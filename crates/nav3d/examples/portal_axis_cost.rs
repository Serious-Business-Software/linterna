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
use fixed::{Angle, Fx, Vec3Fx};
use geom3d::TriMesh3;
use nav3d::{NavAgent3d, NavMesh3d};
fn main() {
    let agent = NavAgent3d {
        radius: Fx::ratio(2, 5),
        height: Fx::ratio(18, 10),
        max_slope: Angle::from_degrees(45),
        max_step: Fx::ratio(35, 100),
    };
    for (w, h) in [(1, 2048), (2048, 1), (64, 64), (8, 8)] {
        let pt = |x: i32, z: i32| Vec3Fx::new(Fx::from_int(x), Fx::ZERO, Fx::from_int(z));
        let v = (0..(w + 1) * (h + 1))
            .map(|i| pt(i % (w + 1), i / (w + 1)))
            .collect();
        let t = (0..w * h)
            .flat_map(|i| {
                let k = (i + i / w) as u32;
                let n = w as u32;
                [[k, k + n + 1, k + 1], [k + 1, k + n + 1, k + n + 2]]
            })
            .collect();
        let tri = TriMesh3::build(v, t).unwrap();
        measure(&format!("build-{w}-{h}"), || {
            NavMesh3d::from_trimesh(black_box(&tri), &agent, &[]).unwrap()
        });
    }
}
