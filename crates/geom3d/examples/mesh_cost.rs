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
use geom3d::TriMesh3;
fn main() {
    for n in [16u32, 64, 128] {
        let v: Vec<_> = (0..(n + 1) * (n + 1))
            .map(|i| {
                Vec3Fx::new(
                    Fx::from_int((i % (n + 1)) as i32),
                    Fx::ZERO,
                    Fx::from_int((i / (n + 1)) as i32),
                )
            })
            .collect();
        let t: Vec<_> = (0..n * n)
            .flat_map(|i| {
                let k = i + i / n;
                [[k, k + n + 1, k + 1], [k + 1, k + n + 1, k + n + 2]]
            })
            .collect();
        measure(&format!("{} triangles", t.len()), || {
            TriMesh3::build(v.clone(), t.clone()).unwrap()
        });
    }
}
