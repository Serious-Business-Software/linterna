use fixed::{Fx, Vec2Fx};
use nav::{DynamicNavMesh, NavError, NavSource};

fn p(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn source() -> NavSource {
    let outer = [p(0, 0), p(30, 0), p(30, 30), p(0, 30)];
    let permanent = vec![vec![p(2, 2), p(5, 2), p(5, 5), p(2, 5)]];
    NavSource::new(&outer, &permanent)
}

#[test]
fn adding_a_box_equals_a_full_rebuild() {
    let mut dynamic = DynamicNavMesh::new(source()).unwrap();
    let obstacle = vec![p(10, 10), p(20, 10), p(20, 20), p(10, 20)];
    let handle = dynamic.add_obstacle(&obstacle).unwrap();
    assert_eq!(handle, 0);
    assert_eq!(dynamic.mesh(), &source().build(&[obstacle]).unwrap());
}

#[test]
fn removing_a_box_equals_a_full_rebuild_without_it() {
    let mut dynamic = DynamicNavMesh::new(source()).unwrap();
    let handle = dynamic.add_box(p(10, 10), p(20, 20)).unwrap();
    assert!(dynamic.remove_obstacle(handle).unwrap());
    assert!(!dynamic.remove_obstacle(handle).unwrap());
    assert_eq!(dynamic.mesh(), &source().build(&[]).unwrap());
}

#[test]
fn two_obstacles_are_applied_in_handle_order() {
    let mut dynamic = DynamicNavMesh::new(source()).unwrap();
    let first = vec![p(8, 8), p(12, 8), p(12, 12), p(8, 12)];
    let second = vec![p(18, 18), p(24, 18), p(24, 24), p(18, 24)];
    let a = dynamic.add_obstacle(&first).unwrap();
    let b = dynamic.add_obstacle(&second).unwrap();
    assert!(a < b);
    assert_eq!(
        dynamic.mesh(),
        &source().build(&[first.clone(), second.clone()]).unwrap()
    );
    dynamic.remove_obstacle(a).unwrap();
    assert_eq!(dynamic.mesh(), &source().build(&[second]).unwrap());
}

#[test]
fn an_obstacle_outside_the_boundary_is_rejected_without_changing_the_mesh() {
    let mut dynamic = DynamicNavMesh::new(source()).unwrap();
    let before = dynamic.mesh().clone();
    let outside = [p(40, 40), p(45, 40), p(45, 45), p(40, 45)];
    assert_eq!(dynamic.add_obstacle(&outside), Err(NavError::HoleOutside));
    assert_eq!(dynamic.mesh(), &before);
}

#[test]
fn a_degenerate_box_is_rejected() {
    let mut dynamic = DynamicNavMesh::new(source()).unwrap();
    assert_eq!(
        dynamic.add_box(p(10, 10), p(10, 20)),
        Err(NavError::Degenerate)
    );
}

#[test]
fn two_runs_build_the_same_dynamic_mesh() {
    let build = || {
        let mut dynamic = DynamicNavMesh::new(source()).unwrap();
        dynamic.add_box(p(10, 10), p(18, 18)).unwrap();
        dynamic.add_box(p(20, 5), p(25, 12)).unwrap();
        dynamic.mesh().clone()
    };
    assert_eq!(build(), build());
}
