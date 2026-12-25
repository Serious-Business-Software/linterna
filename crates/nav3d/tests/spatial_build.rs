use fixed::{Aabb3, Angle, Fx, Vec3Fx};
use game::d3::{ColliderRole3d, SpatialWorld3d};
use nav3d::{NavAgent3d, NavMesh3d};
use std::collections::VecDeque;

fn test_agent() -> NavAgent3d {
    NavAgent3d {
        radius: Fx::ratio(2, 5),
        height: Fx::ratio(18, 10),
        max_slope: Angle::from_degrees(45),
        max_step: Fx::ratio(35, 100),
    }
}

fn can_reach_poly(mesh: &NavMesh3d, start: u32, goal: u32) -> bool {
    let mut seen = vec![false; mesh.polys().len()];
    let mut q = VecDeque::from([start]);
    seen[start as usize] = true;
    while let Some(u) = q.pop_front() {
        if u == goal {
            return true;
        }
        for e in &mesh.polys()[u as usize].neighbors {
            if !seen[e.to as usize] {
                seen[e.to as usize] = true;
                q.push_back(e.to);
            }
        }
    }
    false
}

#[test]
fn from_spatial_builds_navmesh_and_carves_door_blocker() {
    let agent = test_agent();
    let build_room = |door_y_min: i32| {
        let mut s = SpatialWorld3d::new();
        let f = |x0, y0, z0, x1, y1, z1| Aabb3 {
            min: Vec3Fx::new(Fx::from_int(x0), Fx::from_int(y0), Fx::from_int(z0)),
            max: Vec3Fx::new(Fx::from_int(x1), Fx::from_int(y1), Fx::from_int(z1)),
        };
        s.push_aabb(1, ColliderRole3d::Static, f(0, 0, 0, 24, 1, 24));
        s.push_aabb(2, ColliderRole3d::Static, f(0, 1, 9, 10, 5, 11));
        s.push_aabb(3, ColliderRole3d::Static, f(14, 1, 9, 24, 5, 11));
        s.push_aabb(
            4,
            ColliderRole3d::Dynamic,
            f(10, door_y_min, 9, 14, door_y_min + 4, 11),
        );
        NavMesh3d::from_spatial(&s, &agent).expect("navmesh from spatial")
    };

    let open = build_room(5);
    let s_open = open
        .closest_poly(
            Vec3Fx::new(Fx::from_int(12), Fx::ONE, Fx::from_int(18)),
            Fx::ONE,
        )
        .unwrap()
        .0;
    let g_open = open
        .closest_poly(
            Vec3Fx::new(Fx::from_int(12), Fx::ONE, Fx::from_int(4)),
            Fx::ONE,
        )
        .unwrap()
        .0;
    assert!(can_reach_poly(&open, s_open, g_open));

    let closed = build_room(1);
    let s_closed = closed
        .closest_poly(
            Vec3Fx::new(Fx::from_int(12), Fx::ONE, Fx::from_int(18)),
            Fx::ONE,
        )
        .unwrap()
        .0;
    let g_closed = closed
        .closest_poly(
            Vec3Fx::new(Fx::from_int(12), Fx::ONE, Fx::from_int(4)),
            Fx::ONE,
        )
        .unwrap()
        .0;
    assert!(!can_reach_poly(&closed, s_closed, g_closed));
}

#[test]
fn from_spatial_accepts_explicit_nav_tris_and_describe_spatial_roundtrips() {
    let agent = test_agent();
    let mut s = SpatialWorld3d::new();
    let v0 = Vec3Fx::new(Fx::from_int(-2), Fx::ZERO, Fx::from_int(-2));
    let v1 = Vec3Fx::new(Fx::from_int(-2), Fx::ZERO, Fx::from_int(2));
    let v2 = Vec3Fx::new(Fx::from_int(2), Fx::ZERO, Fx::from_int(2));
    let v3 = Vec3Fx::new(Fx::from_int(2), Fx::ZERO, Fx::from_int(-2));
    s.push_nav_tri([v0, v1, v2], true);
    s.push_nav_tri([v0, v2, v3], true);
    let mesh = NavMesh3d::from_spatial(&s, &agent).expect("from nav_tris");
    assert_eq!(mesh.polys().len(), 2);
    let mut out = SpatialWorld3d::new();
    mesh.describe_spatial(&mut out);
    assert_eq!(out.nav_tris.len(), 2);
}
