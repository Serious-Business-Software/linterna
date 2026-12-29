use fixed::{Fx, QuatFx, Vec3Fx, WorldPos3};
use geom3d::{Convex3, HeightField3};
use physics3d::{
    Body3dDef, BodyKind3d, Collider3dDef, ColliderShape3d, CollisionFilter, FixedPhysics3d,
    Physics3dBackend, Physics3dConfig, Physics3dEvent, Pose3, Velocity3,
};

#[test]
fn positive_z_heightfield_keeps_world_queries_after_a_checkpoint() {
    let mut world = FixedPhysics3d::new(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    let origin = WorldPos3::from_units(Fx::from_int(3), Fx::ZERO, Fx::from_int(5));
    let floor = world.add_body(Body3dDef {
        kind: BodyKind3d::Static,
        pose: Pose3 {
            position: origin,
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3::default(),
    });
    let grid = HeightField3::new_positive_z(2, 3, Fx::ONE, vec![Fx::ONE; 6]).unwrap();
    let collider = world
        .add_collider(Collider3dDef {
            body: floor,
            local_pos: Vec3Fx::ZERO,
            local_rot: QuatFx::IDENTITY,
            shape: ColliderShape3d::HeightField(grid),
            filter: CollisionFilter::ALL,
            friction: Fx::ZERO,
            restitution: Fx::ZERO,
            is_sensor: false,
        })
        .unwrap();

    let json = serde_json::to_vec(&world).unwrap();
    let mut restored: FixedPhysics3d = serde_json::from_slice(&json).unwrap();
    assert_eq!(restored, world);

    let start = origin.offset(Vec3Fx::new(
        Fx::ratio(1, 2),
        Fx::from_int(3),
        Fx::ratio(3, 2),
    ));
    for world in [&world, &restored] {
        let ray = world
            .raycast(
                start,
                Vec3Fx::Y.neg(),
                Fx::from_int(4),
                CollisionFilter::ALL,
            )
            .unwrap();
        assert_eq!(ray.collider, collider);
        assert_eq!(ray.distance, Fx::from_int(2));
        let hit = world
            .shape_cast(
                &Convex3::Sphere {
                    radius: Fx::ratio(1, 4),
                },
                Pose3 {
                    position: start,
                    rotation: QuatFx::IDENTITY,
                },
                Vec3Fx::new(Fx::ZERO, Fx::from_int(-4), Fx::ZERO),
                CollisionFilter::ALL,
            )
            .unwrap();
        assert_eq!(hit.collider, collider);
        assert!((hit.fraction - Fx::ratio(7, 16)).abs() <= Fx::ratio(1, 128));
        assert!(hit.normal.y > Fx::ratio(9, 10));
    }

    let falling = restored.add_body(Body3dDef {
        kind: BodyKind3d::Dynamic {
            mass: Fx::ONE,
            ccd: true,
            can_sleep: false,
        },
        pose: Pose3 {
            position: start,
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3 {
            linear: Vec3Fx::new(Fx::ZERO, Fx::from_int(-240), Fx::ZERO),
            angular: Vec3Fx::ZERO,
        },
    });
    let sphere = restored
        .add_collider(Collider3dDef {
            body: falling,
            local_pos: Vec3Fx::ZERO,
            local_rot: QuatFx::IDENTITY,
            shape: ColliderShape3d::Convex(Convex3::Sphere {
                radius: Fx::ratio(1, 4),
            }),
            filter: CollisionFilter::ALL,
            friction: Fx::ZERO,
            restitution: Fx::ZERO,
            is_sensor: false,
        })
        .unwrap();
    assert!(restored.step().iter().any(|event| {
        matches!(event, Physics3dEvent::Contact { a, b, .. } if (*a, *b) == (collider, sphere))
    }));
    let y = origin
        .delta_to(restored.body_state(falling).unwrap().pose.position)
        .y;
    assert!(
        y >= Fx::ONE,
        "CCD must keep the sphere above the terrain: {y:?}"
    );
}

#[test]
fn checkpoint_heightfield_tags_keep_old_payloads_unambiguous() {
    let legacy = serde_json::json!({
        "body": 0,
        "local_pos": [0, 0, 0],
        "local_rot": [0, 0, 0, 1 << 30],
        "shape": {"HeightField": {"cols": 2, "rows": 2, "cell": 65536, "heights": [0, 0, 0, 0]}},
        "filter": {"layers": 1, "mask": 1},
        "friction": 0,
        "restitution": 0,
        "is_sensor": false
    });
    let mut collider: Collider3dDef = serde_json::from_value(legacy.clone()).unwrap();
    let ColliderShape3d::HeightField(grid) = &collider.shape else {
        panic!("expected a height field");
    };
    assert_eq!(grid.bounds().min.z, Fx::ONE.neg());
    assert_eq!(
        serde_json::to_value(&collider).unwrap()["shape"],
        legacy["shape"]
    );

    collider.shape = ColliderShape3d::HeightField(
        HeightField3::new_positive_z(2, 2, Fx::ONE, vec![Fx::ZERO; 4]).unwrap(),
    );
    assert_eq!(
        serde_json::to_value(collider).unwrap()["shape"],
        serde_json::json!({"HeightFieldPositiveZ": legacy["shape"]["HeightField"]})
    );
}

/// A cell whose edges climb 60,000 units, which is more than one `Fx` difference holds.
#[test]
fn a_cast_against_a_steep_positive_z_cell_gets_the_normal_of_its_face() {
    let (low, high) = (Fx::from_int(-30_000), Fx::from_int(30_000));
    let mut world = FixedPhysics3d::new(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    let body = world.add_body(Body3dDef {
        kind: BodyKind3d::Static,
        pose: Pose3 {
            position: WorldPos3::ORIGIN,
            rotation: QuatFx::IDENTITY,
        },
        velocity: Velocity3::default(),
    });
    let grid = HeightField3::new_positive_z(2, 2, high, vec![low, high, low, high]).unwrap();
    world
        .add_collider(Collider3dDef {
            body,
            local_pos: Vec3Fx::ZERO,
            local_rot: QuatFx::IDENTITY,
            shape: ColliderShape3d::HeightField(grid),
            filter: CollisionFilter::ALL,
            friction: Fx::ZERO,
            restitution: Fx::ZERO,
            is_sensor: false,
        })
        .unwrap();
    let hit = world
        .shape_cast(
            &Convex3::Sphere {
                radius: Fx::ratio(1, 4),
            },
            Pose3 {
                position: WorldPos3::from_units(
                    Fx::from_int(15_000),
                    Fx::from_int(50),
                    Fx::from_int(20_000),
                ),
                rotation: QuatFx::IDENTITY,
            },
            Vec3Fx::new(Fx::ZERO, Fx::from_int(-100), Fx::ZERO),
            CollisionFilter::ALL,
        )
        .expect("the sphere falls onto the slope");
    let expected = Vec3Fx::new(Fx::from_int(-2), Fx::ONE, Fx::ZERO).normalize_or_zero();
    let error = hit.normal.sub_sat(expected);
    assert!(error.length() <= Fx::ratio(1, 128), "{:?}", hit.normal);
}
