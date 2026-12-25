mod support;

use fixed::{Angle, Fx, Vec3Fx};
use geom3d::TriMesh3;
use nav3d::{Nav3dError, NavAgent3d, NavMesh3d, OffMeshLink3d};

fn test_agent() -> NavAgent3d {
    NavAgent3d {
        radius: Fx::ratio(2, 5),
        height: Fx::ratio(18, 10),
        max_slope: Angle::from_degrees(45),
        max_step: Fx::ratio(35, 100),
    }
}

#[test]
fn nav3d_astar_and_funnel_route_over_stairs_and_break_ties_deterministically() {
    let agent = test_agent();
    let mesh = support::two_floor_staircase_fixture(&agent);
    let goal = Vec3Fx::new(Fx::ZERO, Fx::from_int(3), Fx::from_int(-6));
    let p1 = mesh.find_path(Vec3Fx::ZERO, goal, 512).unwrap();
    let p2 = mesh.find_path(Vec3Fx::ZERO, goal, 512).unwrap();
    assert_eq!(p1.waypoints, p2.waypoints);
    assert_eq!(*p1.waypoints.last().unwrap(), goal);
    assert!(p1.waypoints.len() >= 3);
    assert!(p1.used_links.is_empty());
}

#[test]
fn symmetric_pillar_tie_breaks_deterministically_and_respects_budget_and_unreachable() {
    let agent = test_agent();
    let q = |x0: i32, x1: i32, z0: i32, z1: i32| {
        [
            Vec3Fx::new(Fx::from_int(x0), Fx::ZERO, Fx::from_int(z0)),
            Vec3Fx::new(Fx::from_int(x0), Fx::ZERO, Fx::from_int(z1)),
            Vec3Fx::new(Fx::from_int(x1), Fx::ZERO, Fx::from_int(z1)),
            Vec3Fx::new(Fx::from_int(x1), Fx::ZERO, Fx::from_int(z0)),
        ]
    };
    let mut verts = Vec::new();
    let mut tris = Vec::new();
    for (x0, x1, z0, z1) in [
        (-3, 3, 2, 5),
        (-3, -1, -2, 2),
        (1, 3, -2, 2),
        (-3, 3, -5, -2),
        (10, 14, -2, 2),
    ] {
        let b = verts.len() as u32;
        verts.extend(q(x0, x1, z0, z1));
        tris.extend([[b, b + 1, b + 2], [b, b + 2, b + 3]]);
    }
    let tri_mesh = TriMesh3::build(verts, tris).expect("symmetric ring");
    let mesh = NavMesh3d::from_trimesh(&tri_mesh, &agent, &[]).expect("ring navmesh");
    let s = Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(4));
    let g = Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(-4));
    let p1 = mesh.find_path(s, g, 64).expect("around pillar");
    let p2 = mesh.find_path(s, g, 64).expect("repeat");
    assert_eq!(p1.waypoints, p2.waypoints);
    assert!(p1.waypoints.len() >= 3);
    assert_eq!(mesh.find_path(s, g, 1), Err(Nav3dError::NodeBudgetExceeded));
    assert_eq!(
        mesh.find_path(s, Vec3Fx::new(Fx::from_int(12), Fx::ZERO, Fx::ZERO), 64),
        Err(Nav3dError::PathNotFound)
    );
}

#[test]
fn find_path_traverses_and_records_off_mesh_links() {
    let agent = test_agent();
    let q = |x0: i32, x1: i32, y: i32| {
        [
            Vec3Fx::new(Fx::from_int(x0), Fx::from_int(y), Fx::from_int(-2)),
            Vec3Fx::new(Fx::from_int(x0), Fx::from_int(y), Fx::from_int(2)),
            Vec3Fx::new(Fx::from_int(x1), Fx::from_int(y), Fx::from_int(2)),
            Vec3Fx::new(Fx::from_int(x1), Fx::from_int(y), Fx::from_int(-2)),
        ]
    };
    let mut verts = Vec::new();
    verts.extend(q(-2, 2, 0));
    verts.extend(q(6, 10, 2));
    let tri_mesh = TriMesh3::build(verts, vec![[0, 1, 2], [0, 2, 3], [4, 5, 6], [4, 6, 7]])
        .expect("two ledges");
    let link = OffMeshLink3d {
        start: Vec3Fx::new(Fx::from_int(2), Fx::ZERO, Fx::ZERO),
        end: Vec3Fx::new(Fx::from_int(6), Fx::from_int(2), Fx::ZERO),
        bidirectional: false,
        cost_scale: Fx::ONE,
    };
    let mesh = NavMesh3d::from_trimesh(&tri_mesh, &agent, &[link]).expect("nav with jump");
    let path = mesh
        .find_path(
            Vec3Fx::new(Fx::from_int(-1), Fx::ZERO, Fx::ZERO),
            Vec3Fx::new(Fx::from_int(9), Fx::from_int(2), Fx::ZERO),
            64,
        )
        .expect("jump path");
    assert_eq!(path.used_links, vec![0]);
    assert_eq!(
        *path.waypoints.last().unwrap(),
        Vec3Fx::new(Fx::from_int(9), Fx::from_int(2), Fx::ZERO)
    );
}
