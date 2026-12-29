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
fn main() {
    for n in [256, 4096, 16384] {
        let mut m = NavMesh {
            vertices: vec![],
            polygons: vec![],
            portals: vec![],
        };
        for i in 0..n {
            let x = i % 128 * 4;
            let y = i / 128 * 4;
            let k = m.vertices.len() as u32;
            m.vertices
                .extend([p(x, y), p(x + 2, y), p(x + 2, y + 2), p(x, y + 2)]);
            m.polygons.push(NavPolygon {
                vertices: vec![k, k + 1, k + 2, k + 3],
                neighbors: vec![None; 4],
            });
        }
        measure(&format!("{n} short"), || {
            m.raycast(black_box(p(1, 1)), p(7, 1)).unwrap()
        });
        measure(&format!("{n} diagonal"), || {
            m.raycast(black_box(p(1, 1)), p(512, 512)).unwrap()
        });
    }
}
