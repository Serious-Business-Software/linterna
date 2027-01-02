use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use physics3d::*;
#[test]
fn poses_match_the_same_instant() {
    let mut w = FixedPhysics3d::new_world(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    let rotation = QuatFx::from_axis_angle(Vec3Fx::X, Angle::from_degrees(8));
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
        shape: ColliderShape3d::Convex(geom3d::Convex3::Box3 {
            half_extents: Vec3Fx::new(Fx::from_int(5), Fx::ONE, Fx::from_int(5)),
        }),
        filter: CollisionFilter::ALL,
        friction: Fx::ONE,
        restitution: Fx::ZERO,
        is_sensor: false,
    })
    .unwrap();
    let pose = Pose3 {
        position: WorldPos3::ORIGIN.offset(Vec3Fx::Y.scale(Fx::ratio(7, 10))),
        rotation: QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(17)),
    };
    let id = Vehicle3d::add_chassis(&mut w, pose).unwrap();
    let car = Vehicle3d::default();
    let mut state = Vehicle3dState {
        spin: [12345, 12345, 987654321, u32::MAX],
    };
    for steer in [-Fx::ONE, Fx::ZERO, Fx::ratio(1, 3), Fx::ONE] {
        let input = Driver3d {
            steer,
            ..Default::default()
        };
        let hits = car.drive(&mut w, id, &mut state, input).unwrap();
        assert!(hits.iter().any(|h| h.ground.is_none()) && hits.iter().any(|h| h.ground.is_some()));
        let actual = car.poses_from_contacts(pose, &hits, &state, steer);
        assert_eq!(Some(actual), car.wheel_poses(&w, id, &state, steer));
        for (i, p) in actual.iter().enumerate() {
            let yaw = if i < 2 {
                QuatFx::from_axis_angle(
                    Vec3Fx::Y,
                    Angle::from_bits(
                        ((-i64::from(steer.raw()) * i64::from(Angle::from_degrees(30).bits()))
                            >> 16) as u32,
                    ),
                )
            } else {
                QuatFx::IDENTITY
            };
            let roll = QuatFx::from_axis_angle(Vec3Fx::X, Angle::from_bits(state.spin[i]));
            assert_eq!(p.rotation, pose.rotation.mul(yaw).mul(roll));
            let down = pose.rotation.rotate(-Vec3Fx::Y);
            let origin = pose.position.offset(pose.rotation.rotate(car.mounts[i]));
            assert_eq!(
                p.position,
                origin.offset(down.scale_sat(hits[i].extension)).rebase()
            );
        }
    }
}
