use fixed::{Fx, QuatFx, Vec3Fx, WorldPos3};
use game::StateHasher;
use geom3d::Convex3;
use physics3d::{
    Body3dDef, BodyKind3d, Collider3dDef, ColliderShape3d, CollisionFilter, FixedPhysics3d,
    Physics3dConfig, Physics3dEvent, Pose3, Velocity3,
};

#[test]
fn sleeping_islands_wake_on_contact_and_sensors_emit_sorted_events() {
    let mut w = FixedPhysics3d::new(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    let floor = w.add_body(Body3dDef {
        kind: BodyKind3d::Static,
        pose: Pose3 {
            position: WorldPos3::from_units(Fx::ZERO, Fx::ratio(-1, 2), Fx::ZERO),
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3::default(),
    });
    w.add_collider(Collider3dDef {
        body: floor,
        local_pos: Vec3Fx::ZERO,
        local_rot: QuatFx::IDENTITY,
        shape: ColliderShape3d::Convex(Convex3::Box3 {
            half_extents: Vec3Fx::new(Fx::from_int(10), Fx::ratio(1, 2), Fx::from_int(10)),
        }),
        filter: CollisionFilter::ALL,
        friction: Fx::ratio(3, 5),
        restitution: Fx::ZERO,
        is_sensor: false,
    });
    let dyn_box = w.add_body(Body3dDef {
        kind: BodyKind3d::Dynamic {
            mass: Fx::ONE,
            ccd: false,
            can_sleep: true,
        },
        pose: Pose3 {
            position: WorldPos3::from_units(Fx::ZERO, Fx::ratio(1, 2), Fx::ZERO),
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3::default(),
    });
    w.add_collider(Collider3dDef {
        body: dyn_box,
        local_pos: Vec3Fx::ZERO,
        local_rot: QuatFx::IDENTITY,
        shape: ColliderShape3d::Convex(Convex3::Box3 {
            half_extents: Vec3Fx::splat(Fx::ratio(1, 2)),
        }),
        filter: CollisionFilter::ALL,
        friction: Fx::ratio(3, 5),
        restitution: Fx::ZERO,
        is_sensor: false,
    });

    for _ in 0..90 {
        w.step_world();
    }
    assert!(w.body_state(dyn_box).unwrap().sleeping);

    let mut h1 = StateHasher::new();
    w.hash_world(&mut h1);
    let mut h2 = StateHasher::new();
    w.hash_world(&mut h2);
    assert_eq!(h1.finish(), h2.finish());

    let dropper = w.add_body(Body3dDef {
        kind: BodyKind3d::Dynamic {
            mass: Fx::ONE,
            ccd: false,
            can_sleep: true,
        },
        pose: Pose3 {
            position: WorldPos3::from_units(Fx::ZERO, Fx::ratio(3, 2), Fx::ZERO),
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3::default(),
    });
    w.add_collider(Collider3dDef {
        body: dropper,
        local_pos: Vec3Fx::ZERO,
        local_rot: QuatFx::IDENTITY,
        shape: ColliderShape3d::Convex(Convex3::Box3 {
            half_extents: Vec3Fx::splat(Fx::ratio(1, 2)),
        }),
        filter: CollisionFilter::ALL,
        friction: Fx::ratio(3, 5),
        restitution: Fx::ZERO,
        is_sensor: false,
    });
    for _ in 0..3 {
        w.step_world();
    }
    assert!(!w.body_state(dyn_box).unwrap().sleeping);

    let sb = w.add_body(Body3dDef {
        kind: BodyKind3d::Static,
        pose: Pose3 {
            position: WorldPos3::from_units(Fx::from_int(30), Fx::ZERO, Fx::ZERO),
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3::default(),
    });
    let sensor = w
        .add_collider(Collider3dDef {
            body: sb,
            local_pos: Vec3Fx::ZERO,
            local_rot: QuatFx::IDENTITY,
            shape: ColliderShape3d::Convex(Convex3::Box3 {
                half_extents: Vec3Fx::splat(Fx::ONE),
            }),
            filter: CollisionFilter::ALL,
            friction: Fx::ZERO,
            restitution: Fx::ZERO,
            is_sensor: true,
        })
        .unwrap();
    let kb = w.add_body(Body3dDef {
        kind: BodyKind3d::Kinematic,
        pose: Pose3 {
            position: WorldPos3::from_units(Fx::from_int(35), Fx::ZERO, Fx::ZERO),
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3::default(),
    });
    let other = w
        .add_collider(Collider3dDef {
            body: kb,
            local_pos: Vec3Fx::ZERO,
            local_rot: QuatFx::IDENTITY,
            shape: ColliderShape3d::Convex(Convex3::Sphere { radius: Fx::ONE }),
            filter: CollisionFilter::ALL,
            friction: Fx::ZERO,
            restitution: Fx::ZERO,
            is_sensor: false,
        })
        .unwrap();
    w.step_world();
    assert!(w.set_kinematic_target(
        kb,
        Pose3 {
            position: WorldPos3::from_units(Fx::from_int(30), Fx::ZERO, Fx::ZERO),
            rotation: QuatFx::IDENTITY,
        }
    ));
    let enter_evs = w.step_world();
    assert!(enter_evs.contains(&Physics3dEvent::SensorEntered { sensor, other }));
    assert!(w.set_kinematic_target(
        kb,
        Pose3 {
            position: WorldPos3::from_units(Fx::from_int(35), Fx::ZERO, Fx::ZERO),
            rotation: QuatFx::IDENTITY,
        }
    ));
    let exit_evs = w.step_world();
    assert!(exit_evs.contains(&Physics3dEvent::SensorExited { sensor, other }));
}

#[test]
fn static_sensors_still_enter_and_exit_without_dynamic_bodies() {
    let mut w = FixedPhysics3d::new(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    let mut add = |is_sensor| {
        let body = w.add_body(Body3dDef {
            kind: BodyKind3d::Static,
            pose: Pose3 {
                position: WorldPos3::ORIGIN,
                rotation: QuatFx::IDENTITY,
            },
            velocity: Velocity3::default(),
        });
        let id = w
            .add_collider(Collider3dDef {
                body,
                local_pos: Vec3Fx::ZERO,
                local_rot: QuatFx::IDENTITY,
                shape: ColliderShape3d::Convex(Convex3::Box3 {
                    half_extents: Vec3Fx::splat(Fx::ONE),
                }),
                filter: CollisionFilter::ALL,
                friction: Fx::ONE,
                restitution: Fx::ZERO,
                is_sensor,
            })
            .unwrap();
        (body, id)
    };
    let (body, other) = add(false);
    let (_, sensor) = add(true);
    assert_eq!(
        w.step_world(),
        vec![Physics3dEvent::SensorEntered { sensor, other }]
    );
    assert!(w.step_world().is_empty());
    assert!(w.set_kinematic_target(
        body,
        Pose3 {
            position: WorldPos3::from_units(Fx::from_int(8), Fx::ZERO, Fx::ZERO),
            rotation: QuatFx::IDENTITY
        }
    ));
    assert_eq!(
        w.step_world(),
        vec![Physics3dEvent::SensorExited { sensor, other }]
    );
}
