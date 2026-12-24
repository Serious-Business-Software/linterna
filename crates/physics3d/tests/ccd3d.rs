use fixed::{Fx, Vec3Fx};
use physics3d::{FixedPhysics3d, conformance};

#[test]
fn ccd_catches_head_on_fast_moving_pair() {
    let collided = conformance::run_head_on_ccd_pair::<FixedPhysics3d>(
        Vec3Fx::new(Fx::from_int(40), Fx::ZERO, Fx::ZERO),
        Vec3Fx::new(Fx::from_int(-40), Fx::ZERO, Fx::ZERO),
        Fx::ratio(1, 5),
    );
    assert!(
        collided,
        "opposing 40 m/s 0.2m bullets must collide, never tunnel"
    );
}

#[test]
fn ccd_prevents_tunneling_against_thin_static_wall() {
    conformance::verify_ccd_prevents_tunneling::<FixedPhysics3d>();
}
