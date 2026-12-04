use physics::*;

fn pose(x: i32, y: i32) -> Pose {
    Pose {
        position: WorldPos::from_units(Fx::from_int(x), Fx::from_int(y)),
        ..Pose::default()
    }
}

fn command_body(id: u64, kind: BodyKind, at: Pose) -> PhysicsCommand {
    PhysicsCommand::InsertBody(
        BodyId(id),
        BodyDef {
            kind,
            pose: at,
            velocity: Velocity::default(),
        },
    )
}

fn dynamic() -> BodyKind {
    BodyKind::Dynamic {
        mass: Fx::ONE,
        inertia: Fx::ONE,
        ccd: false,
        can_sleep: false,
    }
}

fn collider(
    id: u64,
    body: u64,
    shape: ConvexShape,
    friction: Fx,
    restitution: Fx,
) -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        ColliderId(id),
        ColliderDef {
            body: BodyId(body),
            local_pose: LocalPose::default(),
            shape: ColliderShape::Convex(shape),
            filter: CollisionFilter::ALL,
            material: Material {
                friction,
                restitution,
            },
            kind: ColliderKind::Solid,
        },
    )
}

fn box_shape(half: Fx) -> ConvexShape {
    ConvexShape::Box {
        half_extents: Vec2Fx::new(half, half),
    }
}

fn floor(friction: Fx) -> PhysicsCommand {
    collider(
        1,
        1,
        ConvexShape::Aabb {
            half_extents: Vec2Fx::new(Fx::from_int(8), Fx::ONE.div(Fx::from_int(2))),
        },
        friction,
        Fx::ZERO,
    )
}

fn backend(config: &PhysicsConfig) -> Box<dyn PhysicsBackend> {
    let factory = FixedFactory::default();
    let id = factory.id().clone();
    let mut registry = Registry::default();
    registry.register(id.clone(), &factory).unwrap();
    registry.create(&id, config).unwrap()
}

fn setup(friction: Fx, restitution: Fx) -> Vec<PhysicsCommand> {
    vec![
        command_body(1, BodyKind::Static, pose(0, -1)),
        command_body(2, dynamic(), pose(0, 0)),
        floor(friction),
        collider(
            2,
            2,
            box_shape(Fx::ONE.div(Fx::from_int(2))),
            friction,
            restitution,
        ),
    ]
}

#[test]
fn friction_uses_the_minimum_material_and_slows_tangential_motion() {
    let config = PhysicsConfig {
        gravity: Vec2Fx::ZERO,
        ..PhysicsConfig::default()
    };
    let mut free = backend(&config);
    free.step(&setup(Fx::ZERO, Fx::ZERO)).unwrap();
    free.step(&[PhysicsCommand::SetVelocity(
        BodyId(2),
        Velocity {
            linear: Vec2Fx::new(Fx::from_int(4), Fx::from_int(-4)),
            angular: Fx::ZERO,
        },
    )])
    .unwrap();
    let free_speed = free.body(BodyId(2)).unwrap().velocity.linear.x;

    let mut rough = backend(&config);
    rough.step(&setup(Fx::ONE, Fx::ZERO)).unwrap();
    rough
        .step(&[PhysicsCommand::SetVelocity(
            BodyId(2),
            Velocity {
                linear: Vec2Fx::new(Fx::from_int(4), Fx::from_int(-4)),
                angular: Fx::ZERO,
            },
        )])
        .unwrap();
    let rough_speed = rough.body(BodyId(2)).unwrap().velocity.linear.x;
    assert_eq!(free_speed, Fx::from_int(4));
    assert!(rough_speed < free_speed);
    assert!(rough_speed >= Fx::ZERO);
}

#[test]
fn restitution_uses_the_maximum_material_and_reverses_closing_speed() {
    let config = PhysicsConfig {
        gravity: Vec2Fx::ZERO,
        ..PhysicsConfig::default()
    };
    let mut dead = backend(&config);
    dead.step(&setup(Fx::ZERO, Fx::ZERO)).unwrap();
    dead.step(&[PhysicsCommand::SetVelocity(
        BodyId(2),
        Velocity {
            linear: Vec2Fx::new(Fx::ZERO, Fx::from_int(-4)),
            angular: Fx::ZERO,
        },
    )])
    .unwrap();
    let dead_speed = dead.body(BodyId(2)).unwrap().velocity.linear.y;

    let mut bouncy = backend(&config);
    bouncy.step(&setup(Fx::ZERO, Fx::ONE)).unwrap();
    bouncy
        .step(&[PhysicsCommand::SetVelocity(
            BodyId(2),
            Velocity {
                linear: Vec2Fx::new(Fx::ZERO, Fx::from_int(-4)),
                angular: Fx::ZERO,
            },
        )])
        .unwrap();
    let bounce = bouncy.body(BodyId(2)).unwrap().velocity.linear.y;
    assert!(dead_speed >= Fx::ZERO);
    assert!(bounce > Fx::ZERO);
    assert!(bounce > dead_speed);
}

#[test]
fn contact_continuation_survives_a_checkpoint_restore() {
    let config = PhysicsConfig {
        gravity: Vec2Fx::new(Fx::ZERO, Fx::from_int(-10)),
        ..PhysicsConfig::default()
    };
    let mut world = backend(&config);
    world
        .step(&setup(Fx::ONE.div(Fx::from_int(4)), Fx::ZERO))
        .unwrap();
    world
        .step(&[PhysicsCommand::SetVelocity(
            BodyId(2),
            Velocity {
                linear: Vec2Fx::new(Fx::from_int(3), Fx::ZERO),
                angular: Fx::ZERO,
            },
        )])
        .unwrap();
    for _ in 0..10 {
        world.step(&[]).unwrap();
    }
    let checkpoint = world.snapshot();
    let mut restored = backend(&config);
    restored.restore(&checkpoint).unwrap();
    for _ in 0..30 {
        world.step(&[]).unwrap();
        restored.step(&[]).unwrap();
        assert_eq!(world.state_hash(), restored.state_hash());
        assert_eq!(world.body(BodyId(2)), restored.body(BodyId(2)));
    }
}
