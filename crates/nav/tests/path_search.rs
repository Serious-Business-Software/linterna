use fixed::{Fx, Vec2Fx};
use nav::{NavLimits, NavMesh, NavPolygon, PathError};

fn p(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn l_mesh() -> NavMesh {
    let outer = [p(0, 0), p(8, 0), p(8, 3), p(3, 3), p(3, 8), p(0, 8)];
    NavMesh::from_polygons(&outer, &[]).unwrap()
}

fn split_mesh() -> NavMesh {
    let vertices = vec![
        p(0, 0),
        p(4, 0),
        p(4, 4),
        p(0, 4),
        p(10, 0),
        p(14, 0),
        p(14, 4),
        p(10, 4),
    ];
    let polygons = vec![
        NavPolygon {
            vertices: vec![0, 1, 2, 3],
            neighbors: vec![None, None, None, None],
        },
        NavPolygon {
            vertices: vec![4, 5, 6, 7],
            neighbors: vec![None, None, None, None],
        },
    ];
    NavMesh {
        vertices,
        polygons,
        portals: vec![],
    }
}

#[test]
fn locate_returns_the_first_polygon_on_a_shared_edge() {
    let mesh = l_mesh();
    assert_eq!(mesh.locate(p(1, 1)), Some(0));
    assert_eq!(mesh.locate(p(1, 6)), Some(1));
    assert_eq!(mesh.locate(p(30, 30)), None);
}

#[test]
fn a_corridor_crosses_the_l_shape_portal() {
    let mesh = l_mesh();
    let corridor = mesh
        .polygon_path(p(1, 1), p(1, 6), NavLimits { max_nodes: 16 })
        .unwrap();
    assert!(corridor.complete);
    assert_eq!(corridor.polygons, vec![0, 1]);
}

#[test]
fn a_disconnected_goal_is_unreachable() {
    let mesh = split_mesh();
    assert_eq!(
        mesh.polygon_path(p(1, 1), p(11, 1), NavLimits { max_nodes: 16 }),
        Err(PathError::Unreachable)
    );
}

#[test]
fn a_point_outside_the_mesh_is_rejected() {
    let mesh = l_mesh();
    assert_eq!(
        mesh.polygon_path(p(30, 30), p(1, 1), NavLimits { max_nodes: 16 }),
        Err(PathError::StartOutside)
    );
    assert_eq!(
        mesh.polygon_path(p(1, 1), p(30, 30), NavLimits { max_nodes: 16 }),
        Err(PathError::GoalOutside)
    );
}

#[test]
fn a_search_limit_returns_a_partial_corridor_ending_closest_to_the_goal() {
    let mesh = l_mesh();
    let corridor = mesh
        .polygon_path(p(1, 1), p(1, 6), NavLimits { max_nodes: 1 })
        .unwrap();
    assert!(!corridor.complete);
    assert_eq!(corridor.polygons, vec![0]);
}

#[test]
fn the_same_search_on_two_runs_has_the_same_result() {
    let mesh = l_mesh();
    let limits = NavLimits { max_nodes: 2 };
    let a = mesh.polygon_path(p(1, 1), p(1, 6), limits);
    let b = mesh.polygon_path(p(1, 1), p(1, 6), limits);
    assert_eq!(a, b);
}
