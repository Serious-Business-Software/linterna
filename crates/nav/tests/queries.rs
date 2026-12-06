use fixed::{Fx, Vec2Fx};
use nav::{NavMesh, NavRayHit};

fn p(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn square() -> NavMesh {
    NavMesh::from_polygons(&[p(0, 0), p(10, 0), p(10, 10), p(0, 10)], &[]).unwrap()
}

#[test]
fn the_nearest_point_outside_a_square_is_on_its_edge() {
    let mesh = square();
    assert_eq!(mesh.nearest_point(p(20, 5)), Some(p(10, 5)));
    assert_eq!(mesh.nearest_point(p(-3, 12)), Some(p(0, 10)));
    assert_eq!(mesh.nearest_point(p(4, 4)), Some(p(4, 4)));
}

#[test]
fn a_hole_boundary_can_be_the_nearest_walkable_point() {
    let outer = [p(0, 0), p(20, 0), p(20, 20), p(0, 20)];
    let hole = vec![p(6, 6), p(14, 6), p(14, 14), p(6, 14)];
    let mesh = NavMesh::from_polygons(&outer, &[hole]).unwrap();
    let nearest = mesh.nearest_point(p(10, 10)).unwrap();
    assert_eq!(nearest, p(10, 6));
}

#[test]
fn entering_a_square_hits_its_left_edge() {
    let mesh = square();
    let hit = mesh.raycast(p(-5, 5), p(5, 5)).unwrap();
    assert_eq!(
        hit,
        NavRayHit {
            point: p(0, 5),
            polygon: 0,
            distance: Fx::from_int(5),
        }
    );
}

#[test]
fn leaving_a_square_hits_its_right_edge() {
    let mesh = square();
    let hit = mesh.raycast(p(5, 5), p(15, 5)).unwrap();
    assert_eq!(hit.point, p(10, 5));
    assert_eq!(hit.distance, Fx::from_int(5));
}

#[test]
fn a_ray_that_misses_reports_nothing() {
    let mesh = square();
    assert_eq!(mesh.raycast(p(-5, 20), p(15, 20)), None);
}

#[test]
fn repeated_queries_are_identical() {
    let mesh = square();
    let first = mesh.raycast(p(-5, 5), p(15, 5));
    let second = mesh.raycast(p(-5, 5), p(15, 5));
    assert_eq!(first, second);
    assert_eq!(mesh.nearest_point(p(30, 30)), mesh.nearest_point(p(30, 30)));
}
