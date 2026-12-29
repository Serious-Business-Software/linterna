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
use nav::{NavMesh, NavPolygon};
fn p(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}
fn grid(n: u32) -> NavMesh {
    let vertices = (0..(n + 1) * (n + 1))
        .map(|i| p((i % (n + 1)) as i32, (i / (n + 1)) as i32))
        .collect();
    let polygons = (0..n * n)
        .map(|i| {
            let k = i + i / n;
            NavPolygon {
                vertices: vec![k, k + 1, k + n + 2, k + n + 1],
                neighbors: vec![None; 4],
            }
        })
        .collect();
    NavMesh {
        vertices,
        polygons,
        portals: vec![],
    }
}
fn main() {
    for n in [16, 64, 128] {
        let m = grid(n);
        measure(&format!("{n} outside"), || {
            m.nearest_point(black_box(p(n as i32 / 2, -1)))
        });
        measure(&format!("{n} inside"), || {
            m.nearest_point(black_box(p(n as i32 / 2, n as i32 / 2)))
        });
    }
}
