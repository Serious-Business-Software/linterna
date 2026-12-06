use fixed::{Fx, Vec2Fx};
use nav::{NavLimits, NavMesh};

fn p(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn l_mesh() -> NavMesh {
    let outer = [p(0, 0), p(8, 0), p(8, 3), p(3, 3), p(3, 8), p(0, 8)];
    NavMesh::from_polygons(&outer, &[]).unwrap()
}

fn length(points: &[Vec2Fx]) -> u64 {
    let mut total = 0u64;
    for pair in points.windows(2) {
        let dx = i128::from(pair[1].x.raw()) - i128::from(pair[0].x.raw());
        let dy = i128::from(pair[1].y.raw()) - i128::from(pair[0].y.raw());
        total += (dx * dx + dy * dy).isqrt() as u64;
    }
    total
}

#[test]
fn a_funnel_path_rounds_the_inner_corner() {
    let mesh = l_mesh();
    let path = mesh
        .find_path(p(7, 1), p(1, 7), NavLimits { max_nodes: 16 })
        .unwrap();
    assert!(path.complete);
    assert_eq!(path.points.first(), Some(&p(7, 1)));
    assert_eq!(path.points.last(), Some(&p(1, 7)));
    assert!(path.points.contains(&p(3, 3)));
    assert!(path.points.len() <= 3);
}

#[test]
fn a_straight_shot_has_only_its_ends() {
    let mesh = l_mesh();
    let path = mesh
        .find_path(p(1, 1), p(1, 6), NavLimits { max_nodes: 16 })
        .unwrap();
    assert_eq!(path.points, vec![p(1, 1), p(1, 6)]);
}

#[test]
fn a_partial_path_ends_at_the_closest_reachable_point() {
    let mesh = l_mesh();
    let path = mesh
        .find_path(p(7, 1), p(1, 7), NavLimits { max_nodes: 1 })
        .unwrap();
    assert!(!path.complete);
    assert_eq!(path.points.last(), Some(&p(3, 3)));
}

#[test]
fn the_path_is_never_longer_than_the_direct_line_in_an_open_room() {
    let outer = [p(0, 0), p(10, 0), p(10, 10), p(0, 10)];
    let mesh = NavMesh::from_polygons(&outer, &[]).unwrap();
    let path = mesh
        .find_path(p(1, 1), p(9, 9), NavLimits { max_nodes: 16 })
        .unwrap();
    assert_eq!(path.points.len(), 2);
    assert_eq!(length(&path.points), length(&[p(1, 1), p(9, 9)]));
}

#[test]
fn two_runs_produce_the_same_funnel_path() {
    let mesh = l_mesh();
    let limits = NavLimits { max_nodes: 16 };
    let a = mesh.find_path(p(7, 1), p(1, 7), limits);
    let b = mesh.find_path(p(7, 1), p(1, 7), limits);
    assert_eq!(a, b);
}
