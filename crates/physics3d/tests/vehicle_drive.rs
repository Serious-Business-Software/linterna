use fixed::{Fx, QuatFx, Vec3Fx, WorldPos3};
use geom3d::Convex3;
use physics3d::*;

fn setup() -> (FixedPhysics3d, Body3dId) {
    let mut w = FixedPhysics3d::new_world(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    let floor = w.add_body(Body3dDef {
        kind: BodyKind3d::Static,
        pose: Pose3 {
            position: WorldPos3::ORIGIN.offset(-Vec3Fx::Y),
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3::default(),
    });
    w.add_collider(Collider3dDef {
        body: floor,
        local_pos: Vec3Fx::ZERO,
        local_rot: QuatFx::IDENTITY,
        shape: ColliderShape3d::Convex(Convex3::Box3 {
            half_extents: Vec3Fx::new(Fx::from_int(12), Fx::ONE, Fx::from_int(12)),
        }),
        filter: CollisionFilter::ALL,
        friction: Fx::ONE,
        restitution: Fx::ZERO,
        is_sensor: false,
    })
    .unwrap();
    let id = w.add_body(Body3dDef {
        kind: BodyKind3d::Dynamic {
            mass: Fx::ONE,
            ccd: false,
            can_sleep: false,
        },
        pose: Pose3 {
            position: WorldPos3::ORIGIN.offset(Vec3Fx::Y.scale(Fx::ratio(7, 10))),
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3::default(),
    });
    (w, id)
}

#[test]
fn controls_and_slip() {
    let (mut w, id) = setup();
    let mut state = Vehicle3dState::default();
    let car = Vehicle3d::default();
    let gas = Driver3d {
        throttle: Fx::ONE,
        ..Default::default()
    };
    for _ in 0..60 {
        car.drive(&mut w, id, &mut state, gas).unwrap();
        w.step();
    }
    let body = w.body_state(id).unwrap();
    assert!(body.velocity.linear.z < -Fx::from_int(4));
    let poses = car.wheel_poses(&w, id, &state, gas.steer).unwrap();
    assert_ne!(poses[0].rotation, body.pose.rotation);
    assert!(poses[0].position.delta_to(poses[1].position).x > Fx::ONE);
    let mut turn = w.clone();
    for _ in 0..22 {
        car.drive(
            &mut turn,
            id,
            &mut state,
            Driver3d {
                steer: Fx::ONE,
                ..gas
            },
        )
        .unwrap();
        turn.step();
    }
    assert!(turn.body_state(id).unwrap().velocity.angular.y < -Fx::ratio(1, 5));
    let mut skid = w.clone();
    let before = state;
    car.drive(
        &mut skid,
        id,
        &mut state,
        Driver3d {
            handbrake: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(state.spin[2], before.spin[2]);
    assert_ne!(state.spin[0], before.spin[0]);
    assert!(skid.body_state(id).unwrap().velocity.linear.z > body.velocity.linear.z);
    for _ in 0..120 {
        car.drive(
            &mut w,
            id,
            &mut state,
            Driver3d {
                brake: Fx::ONE,
                ..Default::default()
            },
        )
        .unwrap();
        w.step();
    }
    assert_eq!(w.body_state(id).unwrap().velocity, Velocity3::default());
    for _ in 0..15 {
        car.drive(
            &mut w,
            id,
            &mut state,
            Driver3d {
                throttle: -Fx::ONE,
                ..gas
            },
        )
        .unwrap();
        w.step();
    }
    assert!(w.body_state(id).unwrap().velocity.linear.z > Fx::ONE);
    let (mut w, id) = setup();
    w.set_body_velocity(
        id,
        Velocity3 {
            linear: Vec3Fx::X.scale(Fx::from_int(500)),
            ..Default::default()
        },
    );
    car.drive(&mut w, id, &mut state, gas).unwrap();
    let v = w.body_state(id).unwrap().velocity.linear;
    assert!(v.x > Fx::from_int(89) && v.x < Fx::from_int(90));
    assert!(Vec3Fx::new(Fx::from_int(90) - v.x, Fx::ZERO, v.z).length() < Fx::ratio(1, 5));
}

#[test]
fn replay_and_save() {
    let run = |save| {
        let (mut w, id) = setup();
        let mut s = Vehicle3dState::default();
        for t in 0..90 {
            Vehicle3d::default()
                .drive(
                    &mut w,
                    id,
                    &mut s,
                    Driver3d {
                        throttle: Fx::ONE,
                        steer: Fx::ratio(1, 3),
                        ..Default::default()
                    },
                )
                .unwrap();
            w.step();
            if save && t == 46 {
                (w, s) = serde_json::from_slice(&serde_json::to_vec(&(&w, s)).unwrap()).unwrap();
            }
        }
        let mut h = game::StateHasher::new();
        w.hash_into(&mut h);
        s.hash_into(&mut h);
        (h.finish(), s, w.body_state(id))
    };
    assert_eq!(run(false), run(false));
    assert_eq!(run(true), run(false));
}
