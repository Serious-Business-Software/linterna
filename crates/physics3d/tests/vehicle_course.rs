use fixed::{Fx, QuatFx, Vec3Fx, WorldPos3};
use geom3d::HeightField3;
use physics3d::*;

// Start on level ground and take a slope change with the front wheels first.
#[test]
fn crosses_each_road() {
    for profile in ["flat", "ramp", "ridge"] {
        let mut w = FixedPhysics3d::new_world(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
        let heights = (0..33)
            .flat_map(|row| {
                let rise = match profile {
                    "flat" => 0,
                    "ramp" => (20 - row).max(0),
                    _ => (6 - (row - 14_i32).abs()).max(0),
                };
                [Fx::ratio(rise, 8); 7]
            })
            .collect();
        let floor = w.add_body(Body3dDef {
            kind: BodyKind3d::Static,
            pose: Pose3 {
                position: WorldPos3::from_units(Fx::from_int(-3), Fx::ZERO, Fx::from_int(-24)),
                rotation: QuatFx::IDENTITY,
            },
            velocity: Velocity3::default(),
        });
        w.add_collider(Collider3dDef {
            body: floor,
            local_pos: Vec3Fx::ZERO,
            local_rot: QuatFx::IDENTITY,
            shape: ColliderShape3d::HeightField(
                HeightField3::new_positive_z(7, 33, Fx::ONE, heights).unwrap(),
            ),
            filter: CollisionFilter::ALL,
            friction: Fx::ONE,
            restitution: Fx::ZERO,
            is_sensor: false,
        })
        .unwrap();
        let id = Vehicle3d::add_chassis(
            &mut w,
            Pose3 {
                position: WorldPos3::from_units(Fx::ZERO, Fx::from_int(60), Fx::ZERO),
                rotation: QuatFx::IDENTITY,
            },
        )
        .unwrap();
        let mut state = Vehicle3dState::default();
        let mut peak = Fx::ZERO;
        let mut rest = None;
        for tick in 0..640 {
            let input = Driver3d {
                throttle: if tick < 500 { Fx::ZERO } else { Fx::ONE },
                ..Default::default()
            };
            let car = Vehicle3d::default();
            let contacts = car.drive(&mut w, id, &mut state, input).unwrap();
            w.step();
            let body = w.body_state(id).unwrap();
            let at = WorldPos3::ORIGIN.delta_to(body.pose.position);
            assert!(
                at.y > Fx::ratio(1, 4) && body.velocity.angular.length() < Fx::from_int(3),
                "{profile} {tick} {body:?}"
            );
            if (420..500).contains(&tick) {
                assert_eq!(*rest.get_or_insert(body), body);
                assert_eq!(body.velocity, Velocity3::default());
                assert!(contacts.iter().all(|s| s.ground == Some(floor)));
            }
            if tick >= 500 {
                peak = peak.max(at.y);
            }
            if tick == 639 {
                assert!(at.z < -Fx::from_int(14), "{profile} {at:?}");
            }
        }
        assert_eq!(peak > Fx::ONE, profile != "flat");
    }
}
