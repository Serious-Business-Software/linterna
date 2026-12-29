use physics::*;

const STACK_HEIGHT: u64 = 20;
const SETTLE_TICKS: u64 = 180;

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

fn dynamic(can_sleep: bool) -> BodyKind {
    BodyKind::Dynamic {
        mass: Fx::ONE,
        inertia: Fx::ONE,
        ccd: false,
        can_sleep,
    }
}

fn attach(id: u64, shape: ConvexShape) -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        ColliderId(id),
        ColliderDef {
            body: BodyId(id),
            local_pose: LocalPose::default(),
            shape: ColliderShape::Convex(shape),
            filter: CollisionFilter::ALL,
            material: Material::default(),
            kind: ColliderKind::Solid,
        },
    )
}

fn stack(height: u64) -> Vec<PhysicsCommand> {
    let half = Fx::ONE.div(Fx::from_int(2));
    let mut commands = vec![
        command_body(1, BodyKind::Static, pose(0, -1)),
        attach(
            1,
            ConvexShape::Aabb {
                half_extents: Vec2Fx::new(Fx::from_int(8), half),
            },
        ),
    ];
    for id in 2..=height + 1 {
        commands.push(command_body(id, dynamic(true), pose(0, id as i32 - 2)));
        commands.push(attach(
            id,
            ConvexShape::Box {
                half_extents: Vec2Fx::new(half, half),
            },
        ));
    }
    commands
}

fn backend(config: &PhysicsConfig) -> Box<dyn PhysicsBackend> {
    let factory = FixedFactory::default();
    let id = factory.id().clone();
    let mut registry = Registry::default();
    registry.register(id.clone(), &factory).unwrap();
    registry.create(&id, config).unwrap()
}

fn settled(config: &PhysicsConfig) -> Box<dyn PhysicsBackend> {
    let mut world = backend(config);
    world.step(&stack(STACK_HEIGHT)).unwrap();
    for _ in 1..SETTLE_TICKS {
        world.step(&[]).unwrap();
    }
    world
}

#[test]
fn a_box_stack_settles_and_sleeps_within_three_seconds_deterministically() {
    let config = PhysicsConfig::default();
    let first = settled(&config);
    let second = settled(&config);
    assert_eq!(first.state_hash(), second.state_hash());
    assert_eq!(first.snapshot(), second.snapshot());
    for id in 2..=STACK_HEIGHT + 1 {
        let state = first.body(BodyId(id)).unwrap();
        assert!(state.sleeping, "body {id} is still awake");
        assert!(state.velocity.linear.length_raw() <= config.sleep.linear_threshold.raw() as u32);
        assert!(state.velocity.angular.raw().abs() <= config.sleep.angular_threshold.raw());
    }
}

#[test]
fn a_sleeping_island_wakes_on_an_impulse_and_restores_its_history() {
    let config = PhysicsConfig::default();
    let mut world = settled(&config);
    let checkpoint = world.snapshot();
    let mut restored = backend(&config);
    restored.restore(&checkpoint).unwrap();
    for _ in 0..30 {
        world.step(&[]).unwrap();
        restored.step(&[]).unwrap();
        assert_eq!(world.state_hash(), restored.state_hash());
    }
    world
        .step(&[PhysicsCommand::ApplyImpulse {
            body: BodyId(2),
            linear: Vec2Fx::new(Fx::from_int(2), Fx::ZERO),
            angular: Fx::ZERO,
        }])
        .unwrap();
    for id in 2..=STACK_HEIGHT + 1 {
        assert!(
            !world.body(BodyId(id)).unwrap().sleeping,
            "body {id} stayed asleep"
        );
    }
}

#[test]
fn a_body_that_cannot_sleep_keeps_its_island_awake() {
    let config = PhysicsConfig::default();
    let mut world = backend(&config);
    world
        .step(&[
            command_body(1, BodyKind::Static, pose(0, -1)),
            attach(
                1,
                ConvexShape::Aabb {
                    half_extents: Vec2Fx::new(Fx::from_int(8), Fx::ONE.div(Fx::from_int(2))),
                },
            ),
            command_body(2, dynamic(false), pose(0, 0)),
            attach(
                2,
                ConvexShape::Box {
                    half_extents: Vec2Fx::new(
                        Fx::ONE.div(Fx::from_int(2)),
                        Fx::ONE.div(Fx::from_int(2)),
                    ),
                },
            ),
        ])
        .unwrap();
    for _ in 0..SETTLE_TICKS {
        world.step(&[]).unwrap();
    }
    assert!(!world.body(BodyId(2)).unwrap().sleeping);
}

#[test]
fn a_moving_kinematic_support_wakes_a_sleeping_body() {
    let config = PhysicsConfig::default();
    let mut world = backend(&config);
    world
        .step(&[
            command_body(1, BodyKind::Kinematic, pose(0, -1)),
            attach(
                1,
                ConvexShape::Aabb {
                    half_extents: Vec2Fx::new(Fx::from_int(8), Fx::ONE.div(Fx::from_int(2))),
                },
            ),
            command_body(2, dynamic(true), pose(0, 0)),
            attach(
                2,
                ConvexShape::Box {
                    half_extents: Vec2Fx::new(
                        Fx::ONE.div(Fx::from_int(2)),
                        Fx::ONE.div(Fx::from_int(2)),
                    ),
                },
            ),
        ])
        .unwrap();
    for _ in 0..SETTLE_TICKS {
        world.step(&[]).unwrap();
    }
    assert!(world.body(BodyId(2)).unwrap().sleeping);
    world
        .step(&[PhysicsCommand::SetKinematicTarget(BodyId(1), pose(1, -1))])
        .unwrap();
    assert!(!world.body(BodyId(2)).unwrap().sleeping);
}

#[test]
fn isolated_islands_keep_independent_sleep_counters() {
    let config = PhysicsConfig {
        gravity: Vec2Fx::ZERO,
        ..Default::default()
    };
    let mut world = backend(&config);
    world
        .step(&[
            command_body(1, dynamic(true), pose(0, 0)),
            command_body(2, dynamic(false), pose(2, 0)),
        ])
        .unwrap();
    for _ in 1..config.sleep.consecutive_ticks {
        world.step(&[]).unwrap();
    }
    assert!(world.body(BodyId(1)).unwrap().sleeping);
    assert!(!world.body(BodyId(2)).unwrap().sleeping);
}
