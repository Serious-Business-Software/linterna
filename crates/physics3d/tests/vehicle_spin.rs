use fixed::{Fx, QuatFx, Vec3Fx, WorldPos3};
use geom3d::Convex3;
use physics3d::*;

fn setup(height: Fx) -> (FixedPhysics3d, Body3dId) {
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
            half_extents: Vec3Fx::new(Fx::from_int(8), Fx::ONE, Fx::from_int(8)),
        }),
        filter: CollisionFilter::ALL,
        friction: Fx::ONE,
        restitution: Fx::ZERO,
        is_sensor: false,
    })
    .unwrap();
    let id = Vehicle3d::add_chassis(
        &mut w,
        Pose3 {
            position: WorldPos3::ORIGIN.offset(Vec3Fx::Y.scale(height)),
            rotation: QuatFx::IDENTITY,
        },
    )
    .unwrap();
    (w, id)
}

#[test]
fn braking_cannot_amplify_spin() {
    for inertia in [Fx::ratio(1, 2), Fx::ratio(3, 2)] {
        let (mut w, id) = setup(Fx::ratio(7, 10));
        let car = Vehicle3d {
            inertia,
            ..Default::default()
        };
        let mut state = Vehicle3dState::default();
        let spin = Fx::ratio(1, 20);
        w.set_body_velocity(
            id,
            Velocity3 {
                angular: Vec3Fx::Y.scale(spin),
                ..Default::default()
            },
        );
        for _ in 0..180 {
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
            let v = w.body_state(id).unwrap().velocity;
            assert!(v.angular.length() <= spin, "{inertia:?} {v:?}");
        }
        assert_eq!(w.body_state(id).unwrap().velocity, Velocity3::default());
    }
}

#[test]
fn landing_with_yaw_recovers() {
    let (mut w, id) = setup(Fx::from_int(30));
    let car = Vehicle3d {
        inertia: Fx::ratio(1, 2),
        ..Default::default()
    };
    let mut state = Vehicle3dState::default();
    w.set_body_velocity(
        id,
        Velocity3 {
            angular: Vec3Fx::Y.scale(Fx::from_int(2)),
            ..Default::default()
        },
    );
    let mut saved = None;
    for t in 0..480 {
        let input = Driver3d {
            brake: Fx::ONE,
            ..Default::default()
        };
        car.drive(&mut w, id, &mut state, input).unwrap();
        w.step();
        let body = w.body_state(id).unwrap();
        if t == 120 {
            saved = Some(serde_json::to_vec(&(&w, state)).unwrap());
        }
        if t == 121 {
            let (mut other, mut spin): (FixedPhysics3d, Vehicle3dState) =
                serde_json::from_slice(saved.as_ref().unwrap()).unwrap();
            car.drive(&mut other, id, &mut spin, input).unwrap();
            other.step();
            assert_eq!(other.body_state(id), Some(body));
            assert_eq!(spin, state);
        }
        assert!(
            body.velocity.angular.length() <= Fx::from_int(2),
            "{t} {body:?}"
        );
        if t > 360 {
            assert_eq!(body.velocity, Velocity3::default());
        }
    }
}
