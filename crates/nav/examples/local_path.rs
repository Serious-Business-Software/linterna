use fixed::{Fx, Vec2Fx};
use nav::*;
use std::hint::black_box;
fn time<T>(n: usize, mut f: impl FnMut() -> T) -> u128 {
    let mut v = [0u128; 7];
    for t in &mut v {
        let s = std::time::Instant::now();
        for _ in 0..n {
            black_box(f());
        }
        *t = s.elapsed().as_nanos() / n as u128;
    }
    v.sort_unstable();
    v[3]
}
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
        let mut query = || {
            m.polygon_path(black_box(start), black_box(goal), limit)
                .unwrap()
        };
        assert_eq!(query().polygons, vec![n - 2, n - 1]);
        println!("{n} polygons, local path {} ns", time(500, &mut query));
        println!("{n} index construction {} ns", time(5, || m.queries()));
        let mut index = m.queries();
        let mut indexed = || {
            index
                .polygon_path(black_box(start), black_box(goal), limit)
                .unwrap()
        };
        assert_eq!(indexed(), query());
        println!("{n} polygons, indexed path {} ns", time(500, &mut indexed));
    }
}
