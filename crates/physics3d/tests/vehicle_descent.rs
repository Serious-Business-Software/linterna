use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use geom3d::Convex3;
use physics3d::*;

fn course(angle: i32, height: Fx, speed: i32) -> (FixedPhysics3d, Body3dId) {
    let mut w = FixedPhysics3d::new_world(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    let rotation = QuatFx::from_axis_angle(Vec3Fx::X, Angle::from_degrees(-angle));
    for tile in 0..9 {
        let floor = w.add_body(Body3dDef {
            kind: BodyKind3d::Static,
            pose: Pose3 {
                position: WorldPos3::ORIGIN.offset(rotation.rotate(Vec3Fx::new(
                    Fx::ZERO,
                    -Fx::ONE,
                    Fx::from_int(-16 * tile),
                ))),
                rotation,
            },
            velocity: Velocity3::default(),
        });
        w.add_collider(Collider3dDef {
            body: floor,
            local_pos: Vec3Fx::ZERO,
            local_rot: QuatFx::IDENTITY,
            shape: ColliderShape3d::Convex(Convex3::Box3 {
                half_extents: Vec3Fx::new(Fx::from_int(5), Fx::ONE, Fx::from_int(8)),
            }),
            filter: CollisionFilter::ALL,
            friction: Fx::ONE,
            restitution: Fx::ZERO,
            is_sensor: false,
        })
        .unwrap();
    }
    let id = Vehicle3d::add_chassis(
        &mut w,
        Pose3 {
            position: WorldPos3::ORIGIN.offset(rotation.rotate(Vec3Fx::Y.scale(height))),
            rotation,
        },
    )
    .unwrap();
    w.set_body_velocity(
        id,
        Velocity3 {
            linear: rotation.rotate(Vec3Fx::NEG_Z.scale(Fx::from_int(speed))),
            ..Default::default()
        },
    );
    (w, id)
}

#[test]
fn fast_descents_keep_contact() {
    for (angle, speed) in [(20, 60), (30, 40), (30, 85)] {
        let (mut w, id) = course(angle, Fx::ratio(7, 10), speed);
        let mut state = Vehicle3dState::default();
        let car = Vehicle3d::default();
        for t in 0..90 {
            let wheels = car
                .drive(&mut w, id, &mut state, Driver3d::default())
                .unwrap();
            assert!(
                wheels.iter().all(|s| s.ground.is_some()),
                "{angle} {speed} tick {t} {wheels:?}"
            );
            w.step();
            let v = w.body_state(id).unwrap().velocity;
            assert!(
                v.linear.length() > Fx::ratio(speed * 2, 3)
                    && v.angular.length() < Fx::ratio(1, 10),
                "{angle} {t} {v:?}"
            );
        }
    }
}

#[test]
fn hard_landing_replays_across_contact() {
    let (mut w, id) = course(0, Fx::from_int(50), 0);
    let mut state = Vehicle3dState::default();
    let car = Vehicle3d::default();
    let mut landed = false;
    for t in 0..500 {
        let input = Driver3d {
            brake: Fx::ONE,
            ..Default::default()
        };
        let contacts = car.drive(&mut w, id, &mut state, input).unwrap();
        if !landed && contacts[0].ground.is_some() {
            landed = true;
            let (mut saved, mut spin): (FixedPhysics3d, Vehicle3dState) =
                serde_json::from_slice(&serde_json::to_vec(&(&w, state)).unwrap()).unwrap();
            for i in 0..150 {
                w.step();
                saved.step();
                let a = w.body_state(id).unwrap();
                assert_eq!(Some(a), saved.body_state(id));
                assert!(
                    WorldPos3::ORIGIN.delta_to(a.pose.position).y > Fx::ratio(1, 4)
                        && a.velocity.linear.y < Fx::from_int(4)
                );
                assert_eq!(
                    car.wheel_poses(&w, id, &state, Fx::ZERO),
                    car.wheel_poses(&saved, id, &spin, Fx::ZERO)
                );
                let hash = |world: &FixedPhysics3d, s: Vehicle3dState| {
                    let mut h = game::StateHasher::new();
                    world.hash_into(&mut h);
                    s.hash_into(&mut h);
                    h.finish()
                };
                assert_eq!(hash(&w, state), hash(&saved, spin), "{t} {i}");
                car.drive(&mut w, id, &mut state, input).unwrap();
                car.drive(&mut saved, id, &mut spin, input).unwrap();
            }
        }
        w.step();
    }
    assert!(landed);
    assert_eq!(w.body_state(id).unwrap().velocity, Velocity3::default());
}
