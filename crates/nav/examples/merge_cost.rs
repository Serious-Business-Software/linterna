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
use nav::{Triangulation, merge_triangles};
fn main() {
    for n in [8u32, 12, 16, 20] {
        let vertices = (0..(n + 1) * (n + 1))
            .map(|i| {
                Vec2Fx::new(
                    Fx::from_int((i % (n + 1)) as i32),
                    Fx::from_int((i / (n + 1)) as i32),
                )
            })
            .collect();
        let triangles = (0..n * n)
            .flat_map(|i| {
                let k = i + i / n;
                [[k, k + 1, k + n + 1], [k + 1, k + n + 2, k + n + 1]]
            })
            .collect();
        let t = Triangulation {
            vertices,
            triangles,
        };
        measure(&format!("{} triangles", 2 * n * n), || {
            merge_triangles(t.clone())
        });
    }
}
