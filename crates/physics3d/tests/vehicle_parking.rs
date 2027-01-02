use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use geom3d::Convex3;
use physics3d::*;

fn slope(angle: i32, bank: bool, grip: Fx, input: Driver3d, holds: bool) {
    for height in [Fx::ratio(7, 10), Fx::ratio(712, 1000)] {
        check_slope(angle, bank, grip, input, holds, height);
    }
}

fn check_slope(angle: i32, bank: bool, grip: Fx, input: Driver3d, holds: bool, height: Fx) {
    let mut w = FixedPhysics3d::new_world(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    let rotation = QuatFx::from_axis_angle(
        if bank { Vec3Fx::Z } else { Vec3Fx::X },
        Angle::from_degrees(angle),
    );
    let floor = w.add_body(Body3dDef {
        kind: BodyKind3d::Static,
        pose: Pose3 {
            position: WorldPos3::ORIGIN.offset(rotation.rotate(-Vec3Fx::Y)),
            rotation,
        },
        velocity: Velocity3::default(),
    });
    w.add_collider(Collider3dDef {
        body: floor,
        local_pos: Vec3Fx::ZERO,
        local_rot: QuatFx::IDENTITY,
        shape: ColliderShape3d::Convex(Convex3::Box3 {
            half_extents: Vec3Fx::new(Fx::from_int(10), Fx::ONE, Fx::from_int(10)),
        }),
        filter: CollisionFilter::ALL,
        friction: Fx::ONE,
        restitution: Fx::ZERO,
        is_sensor: false,
    })
    .unwrap();
    let start = WorldPos3::ORIGIN.offset(rotation.rotate(Vec3Fx::Y.scale(height)));
    let id = Vehicle3d::add_chassis(
        &mut w,
        Pose3 {
            position: start,
            rotation,
        },
    )
    .unwrap();
    let mut state = Vehicle3dState::default();
    let car = Vehicle3d {
        grip,
        ..Default::default()
    };
    let mut rest = None;
    for t in 1..=600 {
        car.drive(&mut w, id, &mut state, input).unwrap();
        w.step();
        let body = w.body_state(id).unwrap();
        let along = rotation
            .conjugate()
            .rotate(start.delta_to(body.pose.position));
        if holds && t >= 120 {
            assert_eq!(body.velocity, Velocity3::default(), "{angle} {t}");
            assert_eq!(*rest.get_or_insert((body.pose, state)), (body.pose, state));
            assert!(along.z.abs() < Fx::ratio(1, 20) && along.x.abs() < Fx::ratio(1, 20));
        }
        if !holds && along.z > Fx::ratio(1, 2) {
            return;
        }
    }
    assert!(holds, "stuck at {angle} degrees with grip {grip:?}");
}

#[test]
fn service_brake_holds() {
    let brake = Driver3d {
        brake: Fx::ONE,
        ..Default::default()
    };
    for a in [10, 20, 30] {
        slope(a, false, Vehicle3d::default().grip, brake, true);
        slope(a, true, Vehicle3d::default().grip, brake, true);
    }
}

#[test]
fn rear_brakes_share_the_weight() {
    let lock = Driver3d {
        handbrake: true,
        ..Default::default()
    };
    slope(20, true, Vehicle3d::default().grip, lock, true);
    slope(
        20,
        false,
        Vehicle3d::default().grip,
        Driver3d {
            brake: Fx::ratio(1, 100),
            ..lock
        },
        true,
    );
    for a in [10, 20, 28, 29, 30] {
        slope(a, false, Vehicle3d::default().grip, lock, a <= 28);
    }
}

#[test]
fn rest_tolerance_is_not_free_grip() {
    let brake = Driver3d {
        brake: Fx::ONE,
        ..Default::default()
    };
    slope(1, false, Fx::ZERO, brake, false);
    slope(20, false, Fx::ratio(35, 100), brake, false);
}
