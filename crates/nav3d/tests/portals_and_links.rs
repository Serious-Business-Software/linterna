mod support;

use fixed::{Angle, Fx, Vec3Fx};
use game::StateHasher;
use geom3d::TriMesh3;
use nav3d::{NavAgent3d, NavMesh3d, OffMeshLink3d};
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
fn staircase_links_steps_between_floors_with_oriented_portals() {
    let agent = test_agent();
    let mesh = support::two_floor_staircase_fixture(&agent);
    let start = mesh
        .closest_poly(Vec3Fx::ZERO, Fx::ONE)
        .expect("ground start")
        .0;
    let goal = mesh
        .closest_poly(
            Vec3Fx::new(Fx::ZERO, Fx::from_int(3), Fx::from_int(-6)),
            Fx::ONE,
        )
        .expect("upper goal")
        .0;
    assert_ne!(start, goal);
    assert!(
        can_reach_poly(&mesh, start, goal),
        "staircase polys must connect ground to upper floor"
    );
    for (pi, p) in mesh.polys().iter().enumerate() {
        for e in &p.neighbors {
            assert!(e.cost_q16 > 0);
            let a = e.portal_a.sub_sat(p.center);
            let b = e.portal_b.sub_sat(p.center);
            let cross_xz =
                i128::from(a.x.0) * i128::from(b.z.0) - i128::from(a.z.0) * i128::from(b.x.0);
            assert!(
                cross_xz >= 0,
                "poly {pi} -> {} portal not left-right oriented: {cross_xz}",
                e.to
            );
        }
    }
}

#[test]
fn off_mesh_links_respect_directionality_hashing_and_serde() {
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
    verts.extend(q(10, 14, 3));
    let tri_mesh = TriMesh3::build(verts, vec![[0, 1, 2], [0, 2, 3], [4, 5, 6], [4, 6, 7]])
        .expect("two islands");

    let one_way = OffMeshLink3d {
        start: Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::ZERO),
        end: Vec3Fx::new(Fx::from_int(12), Fx::from_int(3), Fx::ZERO),
        bidirectional: false,
        cost_scale: Fx::ONE,
    };
    let m1 = NavMesh3d::from_trimesh(&tri_mesh, &agent, &[one_way]).expect("one way");
    let a = m1.closest_poly(one_way.start, Fx::ONE).unwrap().0;
    let b = m1.closest_poly(one_way.end, Fx::ONE).unwrap().0;
    assert!(can_reach_poly(&m1, a, b));
    assert!(!can_reach_poly(&m1, b, a));

    let mut m2 = NavMesh3d::from_trimesh(&tri_mesh, &agent, &[])
        .unwrap()
        .with_off_mesh_links(&[OffMeshLink3d {
            bidirectional: true,
            ..one_way
        }]);
    assert!(can_reach_poly(&m2, b, a));
    let mut h1 = StateHasher::new();
    let mut h2 = StateHasher::new();
    m1.hash_into(&mut h1);
    m2.hash_into(&mut h2);
    assert_ne!(h1.finish(), h2.finish());

    m2.add_off_mesh_link(one_way);
    let json = serde_json::to_string(&m2).expect("serialize NavMesh3d");
    let decoded: NavMesh3d = serde_json::from_str(&json).expect("deserialize NavMesh3d");
    assert_eq!(decoded, m2);
}
