mod support;

use fixed::{Angle, Fx, Vec3Fx};
use nav3d::NavAgent3d;

#[test]
fn navmesh3d_separates_stacked_floors_and_rejects_low_ceilings() {
    let agent = NavAgent3d {
        radius: Fx::ratio(2, 5),
        height: Fx::ratio(18, 10),
        max_slope: Angle::from_degrees(45),
        max_step: Fx::ratio(35, 100),
    };
    let mesh = support::two_floor_bridge_and_low_duct_fixture(&agent);
    let ground = mesh
        .closest_poly(Vec3Fx::new(Fx::ZERO, Fx::ratio(1, 10), Fx::ZERO), Fx::ONE)
        .unwrap();
    let bridge = mesh
        .closest_poly(Vec3Fx::new(Fx::ZERO, Fx::from_int(3), Fx::ZERO), Fx::ONE)
        .unwrap();
    assert_ne!(ground.0, bridge.0);
    assert!(
        mesh.closest_poly(
            Vec3Fx::new(Fx::from_int(8), Fx::ZERO, Fx::ZERO),
            Fx::ratio(1, 2),
        )
        .is_none()
    );
}

#[test]
fn bounded_projection_matches_exhaustive_stacked_floors() {
    let agent = NavAgent3d {
        radius: Fx::ratio(2, 5),
        height: Fx::ratio(18, 10),
        max_slope: Angle::from_degrees(45),
        max_step: Fx::ratio(35, 100),
    };
    let m = support::two_floor_bridge_and_low_duct_fixture(&agent);
    for x in -9..24 {
        for y in -2..10 {
            for ext in [Fx(-1), Fx::ZERO, Fx::ONE, Fx::from_int(2)] {
                let p = Vec3Fx::new(Fx::ratio(x, 2), Fx::ratio(y, 2), Fx::ONE);
                let limit = ext.max(agent.radius.mul_sat(Fx::from_int(2)));
                let expected = m
                    .polys()
                    .iter()
                    .enumerate()
                    .filter_map(|(i, poly)| {
                        let (v, _) = geom3d::tri::closest_on_triangle(p, poly.verts, [false; 3]);
                        let d = v.sub_sat(p);
                        (ext < Fx::ZERO
                            || (d.y.0.abs() <= ext.0
                                && i64::from(d.x.0).pow(2) + i64::from(d.z.0).pow(2)
                                    <= i64::from(limit.0).pow(2)))
                        .then_some((i as u32, v))
                    })
                    .min_by_key(|(_, v)| v.sub_sat(p).length_sq_raw());
                assert_eq!(m.closest_poly(p, ext), expected);
            }
        }
    }
}
