use physics::*;

fn pose(x: i32, y: i32) -> Pose {
    Pose {
        position: WorldPos::from_units(Fx::from_int(x), Fx::from_int(y)),
        ..Pose::default()
    }
}

fn world() -> (Box<dyn PhysicsBackend>, PhysicsConfig) {
    let config = PhysicsConfig::default();
    let factory = FixedFactory::default();
    let id = factory.id().clone();
    let mut registry = Registry::default();
    registry.register(id.clone(), &factory).unwrap();
    (registry.create(&id, &config).unwrap(), config)
}

fn dynamic(id: u64, at: Pose) -> PhysicsCommand {
    PhysicsCommand::InsertBody(
        BodyId(id),
        BodyDef {
            kind: BodyKind::Dynamic {
                mass: Fx::ONE,
                inertia: Fx::ONE,
                ccd: false,
                can_sleep: true,
            },
            pose: at,
            velocity: Velocity::default(),
        },
    )
}

fn kinematic(id: u64, at: Pose) -> PhysicsCommand {
    PhysicsCommand::InsertBody(
        BodyId(id),
        BodyDef {
            kind: BodyKind::Kinematic,
            pose: at,
            velocity: Velocity::default(),
        },
    )
}

#[test]
fn dynamic_bodies_integrate_gravity_once_per_accepted_tick() {
    let (mut world, config) = world();
    world.step(&[dynamic(1, pose(0, 0))]).unwrap();
    let dt = Fx::ONE.div(Fx::from_int(config.tick_hz as i32));
    let expected_velocity = config.gravity.scale(dt);
    let state = world.body(BodyId(1)).unwrap();
    assert_eq!(state.velocity.linear, expected_velocity);
    assert_eq!(
        state.pose.position,
        WorldPos::from_units(expected_velocity.x.mul(dt), expected_velocity.y.mul(dt))
    );
    assert!(!state.sleeping);
    let second = world.step(&[]).unwrap();
    assert_eq!(second.tick, 2);
    assert_eq!(
        world.body(BodyId(1)).unwrap().velocity.linear,
        expected_velocity.add(config.gravity.scale(dt))
    );
}

#[test]
fn kinematic_targets_move_for_one_tick_then_hold_and_static_bodies_hold() {
    let (mut world, _) = world();
    world
        .step(&[kinematic(1, pose(0, 0)), static_body(2, pose(3, 3))])
        .unwrap();
    assert_eq!(world.body(BodyId(1)).unwrap().pose, pose(0, 0));
    assert_eq!(world.body(BodyId(1)).unwrap().velocity, Velocity::default());
    world
        .step(&[PhysicsCommand::SetKinematicTarget(BodyId(1), pose(1, 0))])
        .unwrap();
    assert_eq!(world.body(BodyId(1)).unwrap().pose, pose(1, 0));
    assert_eq!(world.body(BodyId(2)).unwrap().pose, pose(3, 3));
    world.step(&[]).unwrap();
    assert_eq!(world.body(BodyId(1)).unwrap().pose, pose(1, 0));
    assert_eq!(world.body(BodyId(1)).unwrap().velocity, Velocity::default());
    assert_eq!(world.body(BodyId(2)).unwrap().pose, pose(3, 3));
}

fn static_body(id: u64, at: Pose) -> PhysicsCommand {
    PhysicsCommand::InsertBody(
        BodyId(id),
        BodyDef {
            kind: BodyKind::Static,
            pose: at,
            velocity: Velocity::default(),
        },
    )
}

#[test]
fn a_batch_that_leaves_the_velocity_envelope_is_rejected_atomically() {
    let (mut world, config) = world();
    world.step(&[dynamic(1, pose(0, 0))]).unwrap();
    let before = world.snapshot();
    let before_state = world.body(BodyId(1)).unwrap();
    let limit = config
        .limits
        .max_motion
        .mul(Fx::from_int(config.tick_hz as i32));
    let near = Vec2Fx::new(Fx(limit.raw() - 1), Fx::ZERO);
    let error = world.step(&[
        PhysicsCommand::SetVelocity(
            BodyId(1),
            Velocity {
                linear: near,
                angular: Fx::ZERO,
            },
        ),
        PhysicsCommand::ApplyImpulse {
            body: BodyId(1),
            linear: Vec2Fx::new(Fx(2), Fx::ZERO),
            angular: Fx::ZERO,
        },
    ]);
    assert!(error.is_err());
    assert_eq!(world.snapshot(), before);
    let state = world.body(BodyId(1)).unwrap();
    assert_eq!(state, before_state);
    assert_eq!(world.topology().unwrap().tick(), 1);
}
