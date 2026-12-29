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
use nav::*;
fn main() {
    for n in [100u32, 1000, 5000] {
        let mut m = NavMesh {
            vertices: vec![],
            polygons: vec![],
            portals: vec![],
        };
        let pt = |x: u32, y| Vec2Fx::new(Fx::from_int(x as i32), Fx::from_int(y));
        for i in 0..=n {
            m.vertices.extend([pt(2 * i, 0), pt(2 * i, 2)]);
        }
        for i in 0..n {
            let k = 2 * i;
            m.polygons.push(NavPolygon {
                vertices: vec![k, k + 2, k + 3, k + 1],
                neighbors: vec![None, (i + 1 < n).then_some(i + 1), None, i.checked_sub(1)],
            });
            if i + 1 < n {
                m.portals.push(Portal {
                    from_polygon: i,
                    to_polygon: i + 1,
                    from: k + 2,
                    to: k + 3,
                });
            }
        }
        let limit = NavLimits { max_nodes: 2 };
        let start = pt(2 * n - 3, 1);
        let goal = pt(2 * n - 1, 1);
        let mut q = m.queries();
        assert_eq!(
            q.find_path(start, goal, limit),
            m.find_path(start, goal, limit)
        );
        measure(&format!("{n} local x200"), || {
            for _ in 0..200 {
                black_box(q.find_path(black_box(start), goal, limit).unwrap());
            }
        });
        measure(&format!("{n} cold"), || {
            m.queries().find_path(start, goal, limit).unwrap()
        });
        measure(&format!("{n} full"), || {
            q.find_path(pt(1, 1), goal, NavLimits { max_nodes: n })
                .unwrap()
        });
    }
}
