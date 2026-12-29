use fixed::{Fx, Vec2Fx};
use geom::{GeomError, triangulate, triangulate_simple};
fn p(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx(x), Fx(y))
}

#[test]
fn convex_fans_keep_ear_order_and_final_triangle_rotation() {
    let mut ring = [p(0, 0), p(4, 0), p(6, 2), p(4, 4), p(0, 4), p(-2, 2)];
    for expected in [
        [[5, 0, 1], [5, 1, 2], [5, 2, 3], [3, 4, 5]],
        [[0, 5, 4], [0, 4, 3], [0, 3, 2], [2, 1, 0]],
    ] {
        for _ in 0..ring.len() {
            let mesh = triangulate_simple(&ring).unwrap();
            assert_eq!(mesh.triangles, expected);
            assert_eq!(mesh.vertices, ring);
            assert_eq!(triangulate(&ring, &[]).unwrap(), mesh);
            ring.rotate_left(1);
        }
        ring.reverse();
    }
    assert_eq!(
        triangulate_simple(&ring[..3]).unwrap().triangles,
        [[0, 1, 2]]
    );
}

#[test]
fn concave_ears_and_invalid_inputs_keep_their_original_results() {
    let concave = [p(0, 0), p(4, 0), p(4, 4), p(2, 1), p(0, 4)];
    assert_eq!(
        triangulate_simple(&concave).unwrap().triangles,
        [[1, 2, 3], [0, 1, 3], [0, 3, 4]]
    );
    // A star can turn consistently but is not a simple polygon.
    let star = [p(0, 5), p(3, -4), p(-5, 2), p(5, 2), p(-3, -4)];
    assert_eq!(triangulate_simple(&star), Err(GeomError::SelfIntersecting));
    assert_eq!(
        triangulate_simple(&[p(0, 0), p(1, 0), p(2, 0)]),
        Err(GeomError::Degenerate)
    );
}
