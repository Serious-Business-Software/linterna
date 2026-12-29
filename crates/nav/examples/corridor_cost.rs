//! What a path costs along a straight corridor of many polygons: the search alone, then the whole path.
use fixed::{Fx, Vec2Fx};
use nav::*;
use std::hint::black_box;

/// The median of seven batches, in microseconds per call.
fn time<T>(n: u32, f: impl Fn() -> T) -> u128 {
    let mut batches = [0; 7];
    for batch in &mut batches {
        let started = std::time::Instant::now();
        for _ in 0..n {
            black_box(f());
        }
        *batch = started.elapsed().as_micros() / u128::from(n);
    }
    batches.sort_unstable();
    batches[3]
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
        let (a, b, l) = (pt(1, 1), pt(2 * n - 1, 1), NavLimits { max_nodes: n });
        assert_eq!(m.polygon_path(a, b, l).unwrap().polygons.len(), n as usize);
        println!(
            "{n} polygons: search {} us, whole path {} us",
            time(5, || black_box(&m).polygon_path(a, b, l).unwrap()),
            time(5, || black_box(&m).find_path(a, b, l).unwrap())
        );
    }
}
