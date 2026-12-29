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

#[test]
fn reused_queries_match_one_shot_paths_after_limits_and_errors() {
    for mesh in [l_mesh(), split_mesh()] {
        let mut queries = mesh.queries();
        for max_nodes in [0, 1, 8, 1, 8] {
            let limits = NavLimits { max_nodes };
            for (a, b) in [
                (p(1, 1), p(1, 6)),
                (p(1, 6), p(1, 1)),
                (p(1, 1), p(12, 1)),
                (p(1, 1), p(1, 1)),
                (p(-1, 1), p(1, 1)),
            ] {
                assert_eq!(
                    queries.polygon_path(a, b, limits),
                    mesh.polygon_path(a, b, limits)
                );
                assert_eq!(
                    queries.find_path(a, b, limits),
                    mesh.find_path(a, b, limits)
                );
            }
        }
    }
}

#[test]
fn indexed_boundary_ties_keep_the_first_polygon_across_partitions() {
    let mut mesh = split_mesh();
    mesh.polygons = vec![mesh.polygons[0].clone(); 32];
    let queries = mesh.queries();
    assert_eq!(queries.locate(p(0, 2)), Some(0));
    assert_eq!(queries.locate(p(4, 4)), Some(0));
    assert_eq!(queries.locate(p(5, 4)), None);
    mesh.polygons.clear();
    assert_eq!(mesh.queries().locate(p(0, 0)), None);
}

#[test]
fn partial_results_use_only_current_settled_nodes_and_break_distance_ties_by_id() {
    // Start in the right square. The goal lies above the shared corner,
    // equally far from both lower squares, accessible via the left square.
    let mesh = NavMesh {
        vertices: vec![
            p(0, 0),
            p(4, 0),
            p(8, 0),
            p(0, 4),
            p(4, 4),
            p(8, 4),
            p(0, 8),
            p(4, 8),
        ],
        polygons: vec![
            NavPolygon {
                vertices: vec![0, 1, 4, 3],
                neighbors: vec![None, Some(1), Some(2), None],
            },
            NavPolygon {
                vertices: vec![1, 2, 5, 4],
                neighbors: vec![None, None, None, Some(0)],
            },
            NavPolygon {
                vertices: vec![3, 4, 7, 6],
                neighbors: vec![Some(0), None, None, None],
            },
        ],
        portals: vec![],
    };
    let mut q = mesh.queries();
    for (max_nodes, expected) in [
        (3, vec![1, 0, 2]),
        (0, vec![1]),
        (2, vec![1, 0]),
        (1, vec![1]),
    ] {
        let limits = NavLimits { max_nodes };
        let path = q.polygon_path(p(6, 2), p(4, 6), limits).unwrap();
        assert_eq!(path, mesh.polygon_path(p(6, 2), p(4, 6), limits).unwrap());
        assert_eq!(path.complete, max_nodes == 3);
        assert_eq!(path.polygons, expected);
    }
}
