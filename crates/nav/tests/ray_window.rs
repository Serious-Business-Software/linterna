use fixed::Fx;
use nav::{NavMesh, NavRayHit, geom::Point};
#[test]
fn ray_window_keeps_earlier_fractional_hits_in_both_directions() {
    let p = |x, y| Point::new(Fx(x), Fx(y));
    let mut mesh = NavMesh {
        vertices: vec![],
        polygons: vec![],
        portals: vec![],
    };
    for x in [9, 5, 1] {
        let k = mesh.vertices.len() as u32;
        mesh.vertices.extend([p(x, -5), p(x + 2, -5), p(x + 1, 5)]);
        mesh.polygons.push(nav::NavPolygon {
            vertices: vec![k, k + 1, k + 2],
            neighbors: vec![None; 3],
        });
    }
    // Quantized point and distance for both directions before pruning.
    for (y, (x1, y1, d1), (x2, y2, d2)) in [
        (-5, (1, -4, 2), (11, 3, 2)),
        (-4, (1, -3, 2), (11, 3, 2)),
        (-3, (1, -3, 2), (11, 2, 2)),
        (-2, (1, -2, 2), (11, 2, 2)),
        (-1, (1, -1, 2), (11, 1, 2)),
        (0, (1, 0, 2), (11, 0, 2)),
        (1, (1, 1, 2), (11, -1, 2)),
        (2, (1, 2, 2), (11, -2, 2)),
        (3, (1, 2, 2), (11, -3, 2)),
        (4, (1, 3, 2), (11, -3, 2)),
        (5, (1, 3, 2), (11, -4, 2)),
    ] {
        let a = p(-1, y);
        let b = p(13, -y);
        let f = mesh.raycast(a, b).unwrap();
        let r = mesh.raycast(b, a).unwrap();
        assert_eq!(
            f,
            NavRayHit {
                polygon: 2,
                point: p(x1, y1),
                distance: Fx(d1)
            }
        );
        assert_eq!(
            r,
            NavRayHit {
                polygon: 0,
                point: p(x2, y2),
                distance: Fx(d2)
            }
        );
    }
}
