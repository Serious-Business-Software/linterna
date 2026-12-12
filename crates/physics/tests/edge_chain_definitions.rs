//! Edge and chain colliders validate through `PhysicsConfig` alone (shapes and maps contract,
//! fixed rule 5): owners, kinds, ghosts, segments, point limits, offsets and the scene extent.

use physics::*;
use std::sync::Arc;

fn u(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn owner(kind: BodyKind, x: i32, y: i32, rotation: Angle) -> BodyDef {
    BodyDef {
        kind,
        pose: Pose {
            position: WorldPos::from_units(Fx::from_int(x), Fx::from_int(y)),
            rotation,
        },
        velocity: Velocity::default(),
    }
}

fn fixed_owner() -> BodyDef {
    owner(BodyKind::Static, 0, 0, Angle(0))
}

fn collider(shape: ColliderShape) -> ColliderDef {
    ColliderDef {
        body: BodyId(1),
        local_pose: LocalPose::default(),
        shape,
        filter: CollisionFilter::ALL,
        material: Material::default(),
        kind: ColliderKind::Solid,
    }
}

fn edge(a: Vec2Fx, b: Vec2Fx, ghost: [Option<Vec2Fx>; 2], sided: Sidedness) -> ColliderShape {
    ColliderShape::Edge(EdgeShape { a, b, ghost, sided })
}

fn chain(
    points: Vec<Vec2Fx>,
    closed: bool,
    ghost: [Option<Vec2Fx>; 2],
    sided: Sidedness,
) -> ColliderShape {
    ColliderShape::Chain(ChainShape {
        points: Arc::from(points),
        closed,
        ghost,
        sided,
        first_segment: 0,
    })
}

fn check(def: &ColliderDef, body: BodyDef) -> Result<(), PhysicsError> {
    PhysicsConfig::default().validate_collider(def, body)
}

fn invalid(result: Result<(), PhysicsError>) -> bool {
    matches!(result, Err(PhysicsError::InvalidValue(_)))
}

#[test]
fn edge_and_chain_definitions_validate() {
    let config = PhysicsConfig::default();
    assert_eq!(config.limits.max_shape_extent, Fx::from_int(128));
    assert_eq!(MAX_CHAIN_POINTS, 4096);
    let floor = collider(edge(u(0, 0), u(10, 0), [None, None], Sidedness::Two));
    let walk = collider(chain(
        vec![u(0, 0), u(10, 0), u(20, 5)],
        false,
        [Some(u(-10, 0)), Some(u(30, 5))],
        Sidedness::One,
    ));

    // Owners: static and kinematic only.
    for def in [&floor, &walk] {
        assert_eq!(check(def, fixed_owner()), Ok(()));
        assert_eq!(
            check(def, owner(BodyKind::Kinematic, 5, 5, Angle(0x1000_0000))),
            Ok(())
        );
        let dynamic = BodyKind::Dynamic {
            mass: Fx::ONE,
            inertia: Fx::ONE,
            ccd: false,
            can_sleep: true,
        };
        assert!(invalid(check(def, owner(dynamic, 0, 0, Angle(0)))));
    }

    // Kinds: never sensors, never one-way.
    for kind in [
        ColliderKind::Sensor,
        ColliderKind::OneWay {
            local_normal: Vec2Fx::new(Fx::ZERO, Fx::ONE),
        },
    ] {
        let def = ColliderDef {
            kind,
            ..floor.clone()
        };
        assert!(invalid(check(&def, fixed_owner())));
    }

    // Ghosts need one-sidedness, and a closed chain has none.
    let ghosted_two = collider(edge(
        u(0, 0),
        u(10, 0),
        [Some(u(-5, 0)), None],
        Sidedness::Two,
    ));
    assert!(invalid(check(&ghosted_two, fixed_owner())));
    let ghosted_one = collider(edge(
        u(0, 0),
        u(10, 0),
        [Some(u(-5, 0)), None],
        Sidedness::One,
    ));
    assert_eq!(check(&ghosted_one, fixed_owner()), Ok(()));
    let ring = vec![u(0, 0), u(10, 0), u(10, 10)];
    assert_eq!(
        check(
            &collider(chain(ring.clone(), true, [None, None], Sidedness::One)),
            fixed_owner()
        ),
        Ok(())
    );
    assert!(invalid(check(
        &collider(chain(
            ring.clone(),
            true,
            [Some(u(0, -5)), None],
            Sidedness::One
        )),
        fixed_owner()
    )));

    // Zero segments, including a closed chain's wrap, and segments past the extent on one axis.
    assert!(invalid(check(
        &collider(edge(u(3, 3), u(3, 3), [None, None], Sidedness::Two)),
        fixed_owner()
    )));
    assert!(invalid(check(
        &collider(chain(
            vec![u(0, 0), u(5, 0), u(5, 0)],
            false,
            [None, None],
            Sidedness::Two
        )),
        fixed_owner()
    )));
    assert!(invalid(check(
        &collider(chain(
            vec![u(0, 0), u(5, 0), u(5, 5), u(0, 0)],
            true,
            [None, None],
            Sidedness::One
        )),
        fixed_owner()
    )));
    let long = Vec2Fx::new(Fx::from_int(128), Fx::from_int(-128));
    assert_eq!(
        check(
            &collider(edge(u(0, 0), long, [None, None], Sidedness::Two)),
            fixed_owner()
        ),
        Ok(())
    );
    let past = Vec2Fx::new(Fx(Fx::from_int(128).raw() + 1), Fx::ZERO);
    assert!(invalid(check(
        &collider(edge(u(0, 0), past, [None, None], Sidedness::Two)),
        fixed_owner()
    )));
    assert!(invalid(check(
        &collider(chain(
            vec![u(0, 0), u(0, 100), u(0, 229)],
            false,
            [None, None],
            Sidedness::Two
        )),
        fixed_owner()
    )));
    // Ghosts are not segments: a far ghost needs no segment check.
    assert_eq!(
        check(
            &collider(edge(
                u(0, 0),
                u(10, 0),
                [Some(u(-500, 0)), None],
                Sidedness::One
            )),
            fixed_owner()
        ),
        Ok(())
    );

    // Point limits: two to MAX_CHAIN_POINTS open, three or more closed.
    let line = |n: usize| {
        (0..n)
            .map(|i| u(i as i32 % 2, i as i32))
            .collect::<Vec<_>>()
    };
    assert!(invalid(check(
        &collider(chain(line(1), false, [None, None], Sidedness::Two)),
        fixed_owner()
    )));
    assert_eq!(
        check(
            &collider(chain(line(2), false, [None, None], Sidedness::Two)),
            fixed_owner()
        ),
        Ok(())
    );
    assert!(invalid(check(
        &collider(chain(line(2), true, [None, None], Sidedness::One)),
        fixed_owner()
    )));
    let zigzag = |n: usize| {
        (0..n)
            .map(|i| Vec2Fx::new(Fx((i % 2) as i32 * 1000), Fx(i as i32 * 1000)))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        check(
            &collider(chain(
                zigzag(MAX_CHAIN_POINTS),
                false,
                [None, None],
                Sidedness::Two
            )),
            fixed_owner()
        ),
        Ok(())
    );
    assert!(invalid(check(
        &collider(chain(
            zigzag(MAX_CHAIN_POINTS + 1),
            false,
            [None, None],
            Sidedness::Two
        )),
        fixed_owner()
    )));
    let mut late = collider(chain(line(3), false, [None, None], Sidedness::Two));
    if let ColliderShape::Chain(shape) = &mut late.shape {
        shape.first_segment = u32::MAX - 1;
    }
    assert_eq!(check(&late, fixed_owner()), Ok(()));
    if let ColliderShape::Chain(shape) = &mut late.shape {
        shape.first_segment = u32::MAX;
    }
    assert!(invalid(check(&late, fixed_owner())));

    // Offsets: anywhere inside the scene, unlike convex and tile colliders.
    let far = ColliderDef {
        local_pose: LocalPose {
            offset: u(10_000, -12_000),
            rotation: Angle(0),
        },
        ..floor.clone()
    };
    assert_eq!(check(&far, fixed_owner()), Ok(()));
    let far_box = ColliderDef {
        shape: ColliderShape::Convex(ConvexShape::Circle { radius: Fx::ONE }),
        ..far.clone()
    };
    assert!(check(&far_box, fixed_owner()).is_err());

    // Every placed point, ghosts included, inside the scene extent of 16,384 units.
    let edge_of_scene = ColliderDef {
        local_pose: LocalPose {
            offset: u(16_380, 0),
            rotation: Angle(0),
        },
        ..floor.clone()
    };
    assert_eq!(
        check(&edge_of_scene, owner(BodyKind::Static, -10, 0, Angle(0))),
        Ok(())
    );
    assert!(invalid(check(&edge_of_scene, fixed_owner())));
    let ghost_out = ColliderDef {
        local_pose: LocalPose {
            offset: u(16_380, 0),
            rotation: Angle(0),
        },
        ..ghosted_one.clone()
    };
    assert_eq!(
        check(&ghost_out, owner(BodyKind::Static, -10, 0, Angle(0))),
        Ok(())
    );
    let tail = collider(edge(
        u(0, 0),
        u(1, 0),
        [None, Some(u(20, 0))],
        Sidedness::One,
    ));
    let tail = ColliderDef {
        local_pose: LocalPose {
            offset: u(16_370, 0),
            rotation: Angle(0),
        },
        ..tail
    };
    assert!(invalid(check(&tail, fixed_owner())));
    // The owner's rotation turns the offset: a half turn moves it to the far side.
    assert!(invalid(check(
        &edge_of_scene,
        owner(BodyKind::Kinematic, 10, 0, Angle(0))
    )));
    assert_eq!(
        check(
            &edge_of_scene,
            owner(BodyKind::Kinematic, 10, 0, Angle(0x8000_0000))
        ),
        Ok(())
    );
    let rotated = ColliderDef {
        local_pose: LocalPose {
            offset: u(16_380, 0),
            rotation: Angle(0x8000_0000),
        },
        ..floor.clone()
    };
    assert_eq!(check(&rotated, fixed_owner()), Ok(()));
}
