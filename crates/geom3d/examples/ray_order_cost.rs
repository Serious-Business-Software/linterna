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
use fixed::{Fx, Ray3, Vec3Fx};
use geom3d::TriMesh3;
fn main() {
    for n in [32, 512, 2048] {
        let mut v = vec![];
        let mut t = vec![];
        for i in 0..n {
            let z = Fx::from_int(i);
            let p = |x, y| Vec3Fx::new(Fx::from_int(x), Fx::from_int(y), z);
            v.extend([p(-1, -1), p(1, -1), p(0, 1)]);
            let k = i as u32 * 3;
            t.push([k, k + 1, k + 2]);
        }
        let m = TriMesh3::build(v, t).unwrap();
        for dir in [1, -1] {
            let ray = Ray3::new(
                Vec3Fx::new(
                    Fx::ZERO,
                    Fx::ZERO,
                    Fx::from_int(if dir == 1 { -1 } else { n }),
                ),
                Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(dir)),
                Fx::from_int(n + 2),
            )
            .unwrap();
            assert_eq!(
                m.raycast(ray).unwrap().0,
                if dir == 1 { 0 } else { n as u32 - 1 }
            );
            measure(&format!("{n} layers direction {dir}"), || {
                for _ in 0..50 {
                    black_box(m.raycast(black_box(ray)));
                }
            });
        }
    }
}
