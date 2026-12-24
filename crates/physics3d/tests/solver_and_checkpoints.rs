use fixed::{Fx, QuatFx, Vec3Fx, WorldPos3};
use game::StateHasher;
use geom3d::{Convex3, HeightField3, TriMesh3};
use physics3d::{
    Body3dDef, BodyKind3d, Collider3dDef, ColliderShape3d, CollisionFilter, FixedPhysics3d,
    Physics3dBackend, Physics3dConfig, Physics3dEvent, Pose3, Velocity3, conformance,
};

#[test]
fn checkpoint_restore_matches_uninterrupted_stack_hashes() {
    let (full_hash, restored_hash) =
        conformance::verify_three_box_stack_checkpoint::<FixedPhysics3d>(120, 300);
    assert_eq!(full_hash, restored_hash);
    let mut h = StateHasher::new();
    conformance::verify_sleeping_pile_settles::<FixedPhysics3d>(&mut h);
    let h1 = h.finish();

    let mut h2_builder = StateHasher::new();
    conformance::verify_sleeping_pile_settles::<FixedPhysics3d>(&mut h2_builder);
    assert_eq!(h1, h2_builder.finish());
}

#[test]
fn verify_sensor_enter_exit_events() {
    let mut w = FixedPhysics3d::new_world(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    let sb = w.add_body(Body3dDef {
        kind: BodyKind3d::Static,
        pose: Pose3 {
            position: WorldPos3::ORIGIN,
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
            position: WorldPos3::from_units(Fx::from_int(5), Fx::ZERO, Fx::ZERO),
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3::default(),
    });
    let mover = w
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

    assert!(w.step().is_empty());

    assert!(w.set_kinematic_target(
        kb,
        Pose3 {
            position: WorldPos3::ORIGIN,
            rotation: QuatFx::IDENTITY,
        }
    ));
    assert_eq!(
        w.step(),
        vec![Physics3dEvent::SensorEntered {
            sensor,
            other: mover
        }]
    );
    assert!(w.step().is_empty());

    assert!(w.set_kinematic_target(
        kb,
        Pose3 {
            position: WorldPos3::from_units(Fx::from_int(5), Fx::ZERO, Fx::ZERO),
            rotation: QuatFx::IDENTITY,
        }
    ));
    assert_eq!(
        w.step(),
        vec![Physics3dEvent::SensorExited {
            sensor,
            other: mover
        }]
    );
}

#[test]
fn verify_world_raycast_and_shape_cast_filters() {
    let mut cfg = Physics3dConfig::standard(60, WorldPos3::ORIGIN);
    cfg.gravity = Vec3Fx::ZERO;
    let mut w = FixedPhysics3d::new_world(cfg);

    let b1 = w.add_body(Body3dDef {
        kind: BodyKind3d::Static,
        pose: Pose3 {
            position: WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(-5)),
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3::default(),
    });
    let c1 = w
        .add_collider(Collider3dDef {
            body: b1,
            local_pos: Vec3Fx::ZERO,
            local_rot: QuatFx::IDENTITY,
            shape: ColliderShape3d::Convex(Convex3::Box3 {
                half_extents: Vec3Fx::splat(Fx::ONE),
            }),
            filter: CollisionFilter {
                layers: 0b01,
                mask: 0b01,
            },
            friction: Fx::ZERO,
            restitution: Fx::ZERO,
            is_sensor: false,
        })
        .unwrap();

    let b2 = w.add_body(Body3dDef {
        kind: BodyKind3d::Static,
        pose: Pose3 {
            position: WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(-9)),
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3::default(),
    });
    let tri = TriMesh3::build(
        vec![
            Vec3Fx::new(Fx::from_int(-2), Fx::from_int(-2), Fx::ZERO),
            Vec3Fx::new(Fx::from_int(2), Fx::from_int(-2), Fx::ZERO),
            Vec3Fx::new(Fx::ZERO, Fx::from_int(2), Fx::ZERO),
        ],
        vec![[0, 1, 2]],
    )
    .unwrap();
    let c2 = w
        .add_collider(Collider3dDef {
            body: b2,
            local_pos: Vec3Fx::ZERO,
            local_rot: QuatFx::IDENTITY,
            shape: ColliderShape3d::TriMesh(tri),
            filter: CollisionFilter {
                layers: 0b10,
                mask: 0b10,
            },
            friction: Fx::ZERO,
            restitution: Fx::ZERO,
            is_sensor: false,
        })
        .unwrap();

    let b3 = w.add_body(Body3dDef {
        kind: BodyKind3d::Static,
        pose: Pose3 {
            position: WorldPos3::from_units(Fx::from_int(50), Fx::ZERO, Fx::ZERO),
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3::default(),
    });
    let hf = HeightField3::new(2, 2, Fx::from_int(4), vec![Fx::ZERO; 4]).unwrap();
    let c3 = w
        .add_collider(Collider3dDef {
            body: b3,
            local_pos: Vec3Fx::ZERO,
            local_rot: QuatFx::IDENTITY,
            shape: ColliderShape3d::HeightField(hf),
            filter: CollisionFilter {
                layers: 0b100,
                mask: 0b100,
            },
            friction: Fx::ZERO,
            restitution: Fx::ZERO,
            is_sensor: false,
        })
        .unwrap();

    let r1 = w
        .raycast(
            WorldPos3::ORIGIN,
            Vec3Fx::NEG_Z,
            Fx::from_int(20),
            CollisionFilter {
                layers: 0b01,
                mask: 0b01,
            },
        )
        .expect("ray hits box c1");
    assert_eq!(r1.collider, c1);
    assert!((r1.distance - Fx::from_int(4)).abs() <= Fx::ratio(1, 50));

    let r2 = w
        .raycast(
            WorldPos3::ORIGIN,
            Vec3Fx::NEG_Z,
            Fx::from_int(20),
            CollisionFilter {
                layers: 0b10,
                mask: 0b10,
            },
        )
        .expect("ray filters past c1 and hits trimesh c2");
    assert_eq!(r2.collider, c2);
    assert!((r2.distance - Fx::from_int(9)).abs() <= Fx::ratio(1, 50));

    let sphere = Convex3::Sphere {
        radius: Fx::ratio(1, 2),
    };
    let s1 = w
        .shape_cast(
            &sphere,
            Pose3 {
                position: WorldPos3::ORIGIN,
                rotation: QuatFx::IDENTITY,
            },
            Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(-10)),
            CollisionFilter {
                layers: 0b01,
                mask: 0b01,
            },
        )
        .expect("sphere cast hits box c1");
    assert_eq!(s1.collider, c1);
    assert!((s1.fraction - Fx::ratio(35, 100)).abs() <= Fx::ratio(1, 50));

    let s3 = w
        .shape_cast(
            &sphere,
            Pose3 {
                position: WorldPos3::from_units(
                    Fx::from_int(52),
                    Fx::from_int(2),
                    Fx::from_int(-2),
                ),
                rotation: QuatFx::IDENTITY,
            },
            Vec3Fx::new(Fx::ZERO, Fx::from_int(-4), Fx::ZERO),
            CollisionFilter {
                layers: 0b100,
                mask: 0b100,
            },
        )
        .expect("sphere cast hits heightfield c3");
    assert_eq!(s3.collider, c3);
}
