use fixed::{Fx, QuatFx, Vec3Fx, WorldPos3};
use geom3d::Convex3;
use physics3d::*;

#[test]
fn fall_settles_without_creep() {
    let mut w = FixedPhysics3d::new_world(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    let mut id = Body3dId(0);
    for (kind, y, half, layers) in [
        (
            BodyKind3d::Static,
            -1,
            Vec3Fx::new(Fx::from_int(8), Fx::ONE, Fx::from_int(8)),
            1,
        ),
        (
            BodyKind3d::Dynamic {
                mass: Fx::ONE,
                ccd: false,
                can_sleep: false,
            },
            100,
            Vec3Fx::new(Fx::ONE, Fx::ratio(1, 5), Fx::from_int(2)),
            2,
        ),
    ] {
        id = w.add_body(Body3dDef {
            kind,
            pose: Pose3 {
                position: WorldPos3::from_units(Fx::ZERO, Fx::from_int(y), Fx::ZERO),
                rotation: QuatFx::IDENTITY,
            },
            velocity: Velocity3::default(),
        });
        w.add_collider(Collider3dDef {
            body: id,
            local_pos: Vec3Fx::ZERO,
            local_rot: QuatFx::IDENTITY,
            shape: ColliderShape3d::Convex(Convex3::Box3 { half_extents: half }),
            filter: CollisionFilter {
                layers,
                mask: u32::MAX,
            },
            friction: Fx::ONE,
            restitution: Fx::ZERO,
            is_sensor: false,
        })
        .unwrap();
    }
    let car = Vehicle3d::default();
    let mut rest = None;
    for t in 0..1200 {
        let wheels = car.suspend(&mut w, id).unwrap();
        w.step();
        let state = w.body_state(id).unwrap();
        let y = WorldPos3::ORIGIN.delta_to(state.pose.position).y;
        assert!(
            y > Fx::ratio(1, 4) && state.velocity.linear.y <= Fx::from_int(4),
            "{t} {state:?}"
        );
        if t == 0 {
            assert!(wheels.iter().all(|s| s.ground.is_none()));
        }
        if t > 700 {
            assert!(wheels.iter().all(|s| s.load > Fx::ZERO));
            assert_eq!(state.velocity, Velocity3::default());
            assert_eq!(*rest.get_or_insert(state.pose), state.pose);
            assert!((y - Fx::ratio(7, 10)).abs() < Fx::ratio(1, 100));
        }
    }
}
