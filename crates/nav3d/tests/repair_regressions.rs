use fixed::{Aabb3, Angle, Fx, Vec3Fx};
use game::d3::{ColliderRole3d, SpatialBody3d, SpatialShape3d, SpatialWorld3d};
use geom3d::TriMesh3;
use nav3d::{NavAgent3d, NavMesh3d, OffMeshLink3d};

fn fx(n: i32, d: i32) -> Fx {
    Fx::ratio(n, d)
}

fn v(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(Fx::from_int(x), Fx::from_int(y), Fx::from_int(z))
}

fn default_agent() -> NavAgent3d {
    NavAgent3d {
        radius: fx(2, 5),
        height: fx(18, 10),
        max_slope: Angle::from_degrees(45),
        max_step: fx(35, 100),
    }
}

#[test]
fn straight_ramp_corridor_preserves_centerline_at_inflections() {
    let verts = vec![
        v(-2, 0, 2),
        v(2, 0, 2),
        v(2, 0, 0),
        v(-2, 0, 0),
        v(2, 2, -4),
        v(-2, 2, -4),
        v(2, 2, -6),
        v(-2, 2, -6),
    ];
    let tris = vec![
        [0, 1, 2],
        [0, 2, 3],
        [3, 2, 4],
        [3, 4, 5],
        [5, 4, 6],
        [5, 6, 7],
    ];
    let mesh = TriMesh3::build(verts, tris).unwrap();
    let nav = NavMesh3d::from_trimesh(&mesh, &default_agent(), &[]).unwrap();
    let path = nav.find_path(v(1, 0, 2), v(1, 2, -6), 64).unwrap();
    assert!(
        path.waypoints.len() >= 3,
        "expected intermediate ramp inflection waypoints, got {:?}",
        path.waypoints
    );
    for wp in &path.waypoints {
        assert!(
            (wp.x - Fx::from_int(1)).abs() <= fx(1, 16),
            "centerline waypoint drifted off x=1: {:?}",
            path.waypoints
        );
    }
}

#[test]
fn directed_off_mesh_link_keeps_start_before_end_when_cross_xz_negative() {
    let verts = vec![
        v(-2, 0, -2),
        v(0, 0, 2),
        v(2, 0, -2),
        v(0, 3, -2),
        v(2, 3, 2),
        v(4, 3, -2),
    ];
    let tris = vec![[0, 1, 2], [3, 4, 5]];
    let mesh = TriMesh3::build(verts, tris).unwrap();
    let link = OffMeshLink3d {
        start: v(0, 0, 1),
        end: v(2, 3, 1),
        bidirectional: false,
        cost_scale: Fx::ONE,
    };
    let nav = NavMesh3d::from_trimesh(&mesh, &default_agent(), &[link]).unwrap();
    let path = nav.find_path(v(-1, 0, -1), v(3, 3, -1), 64).unwrap();
    assert_eq!(path.used_links, vec![0]);
    let s_idx = path
        .waypoints
        .iter()
        .position(|&p| p == link.start)
        .expect("path must visit link.start");
    let e_idx = path
        .waypoints
        .iter()
        .position(|&p| p == link.end)
        .expect("path must visit link.end");
    assert!(
        s_idx < e_idx,
        "directed link reversed: waypoints = {:?}",
        path.waypoints
    );
}

#[test]
fn large_coordinate_mesh_builds_queries_and_paths_without_overflow() {
    let verts = vec![
        v(-20_000, -20_000, -20_000),
        v(-20_000, -20_000, 20_000),
        v(20_000, -20_000, 20_000),
        v(20_000, -20_000, -20_000),
        v(-100, 20_000, -100),
        v(-100, 20_000, 100),
        v(100, 20_000, 100),
    ];
    let tris = vec![[0, 1, 2], [0, 2, 3], [4, 5, 6]];
    let mesh = TriMesh3::build(verts, tris).unwrap();
    let nav = NavMesh3d::from_trimesh(&mesh, &default_agent(), &[]).unwrap();
    let hit = nav.closest_poly(v(0, -20_000, 0), Fx::from_int(2));
    assert!(hit.is_some());
    let path = nav
        .find_path(v(-19_000, -20_000, -19_000), v(19_000, -20_000, 19_000), 64)
        .unwrap();
    assert!(path.waypoints.len() >= 2);
}

#[test]
fn spatial_steps_within_max_step_connect_and_1ulp_sliver_blocked() {
    let mut sp = SpatialWorld3d::new();
    let push_box = |sp: &mut SpatialWorld3d, min: Vec3Fx, max: Vec3Fx| {
        sp.bodies.push(SpatialBody3d {
            draw_id: 0,
            role: ColliderRole3d::Static,
            shape: SpatialShape3d::Aabb(Aabb3 { min, max }),
        });
    };
    push_box(
        &mut sp,
        Vec3Fx::new(Fx::ZERO, fx(-1, 2), Fx::ZERO),
        Vec3Fx::new(Fx::from_int(2), Fx::ZERO, Fx::from_int(2)),
    );
    push_box(
        &mut sp,
        Vec3Fx::new(Fx::from_int(2), fx(-1, 2), Fx::ZERO),
        Vec3Fx::new(Fx::from_int(4), fx(1, 4), Fx::from_int(2)),
    );
    push_box(
        &mut sp,
        Vec3Fx::new(Fx::from_int(4), fx(-1, 2), Fx::ZERO),
        Vec3Fx::new(Fx::from_int(6), fx(1, 2), Fx::from_int(2)),
    );

    // Overlapping tall walls leaving a [10, 10 + 1 ulp] sliver inside the first wall:
    // midpoint() rounds down to b[0] so old check falsely emits a walkable polygon inside the wall.
    let agent = default_agent();
    let r_in = agent.radius.sub_sat(fx(1, 32));
    push_box(
        &mut sp,
        Vec3Fx::new(Fx::from_int(10), Fx::ZERO, Fx::ZERO),
        Vec3Fx::new(Fx::from_int(12), fx(1, 2), Fx::from_int(2)),
    );
    push_box(
        &mut sp,
        Vec3Fx::new(
            Fx::from_int(10).add_sat(r_in),
            fx(1, 2),
            Fx::ZERO.add_sat(r_in),
        ),
        Vec3Fx::new(
            Fx::from_int(11),
            Fx::from_int(3),
            Fx::from_int(2).sub_sat(r_in),
        ),
    );
    push_box(
        &mut sp,
        Vec3Fx::new(
            Fx(Fx::from_int(10).add_sat(r_in).0 + 1),
            fx(1, 2),
            Fx::ZERO.add_sat(r_in),
        ),
        Vec3Fx::new(
            Fx::from_int(12),
            Fx::from_int(3),
            Fx::from_int(2).sub_sat(r_in),
        ),
    );

    let nav = NavMesh3d::from_spatial(&sp, &agent).unwrap();
    let wall_polys = nav
        .polys()
        .iter()
        .filter(|p| {
            p.center.y == fx(1, 2)
                && p.center.x >= Fx::from_int(10)
                && p.center.x <= Fx::from_int(12)
        })
        .count();
    assert_eq!(
        wall_polys, 0,
        "1-ulp sliver inside solid wall must not spawn walkable navmesh polygons"
    );
    let path = nav
        .find_path(
            Vec3Fx::new(Fx::ONE, Fx::ZERO, Fx::ONE),
            Vec3Fx::new(Fx::from_int(5), fx(1, 2), Fx::ONE),
            128,
        )
        .unwrap();
    assert!(path.waypoints.len() >= 2);
}
