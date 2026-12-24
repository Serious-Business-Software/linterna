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
