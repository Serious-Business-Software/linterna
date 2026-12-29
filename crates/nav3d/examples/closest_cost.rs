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
    for n in [12u32, 32] {
        let v = (0..(n + 1) * (n + 1))
            .map(|i| {
                Vec3Fx::new(
                    Fx::from_int((i % (n + 1)) as i32),
                    Fx::ZERO,
                    Fx::from_int((i / (n + 1)) as i32),
                )
            })
            .collect();
        let t = (0..n * n)
            .flat_map(|i| {
                let k = i + i / n;
                [[k, k + n + 1, k + 1], [k + 1, k + n + 1, k + n + 2]]
            })
            .collect();
        let tri = TriMesh3::build(v, t).unwrap();
        let m = NavMesh3d::from_trimesh(&tri, &agent, &[]).unwrap();
        assert_eq!(m.polys().len(), (2 * n * n) as usize);
        measure(&format!("{n} closest x100"), || {
            for i in 0..100 {
                let p = Vec3Fx::new(Fx::ratio(i, 10), Fx::ZERO, Fx::ONE);
                black_box(m.closest_poly(black_box(p), Fx::ONE).unwrap());
            }
        });
    }
}
