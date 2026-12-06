use physics::*;

const QUARTER_TURN: u32 = 1 << 30;

fn backend(config: &PhysicsConfig) -> Box<dyn PhysicsBackend> {
    let factory = FixedFactory::default();
    let id = factory.id().clone();
    let mut registry = Registry::default();
    registry.register(id.clone(), &factory).unwrap();
    registry.create(&id, config).unwrap()
}

fn spinning(angular: Fx) -> Vec<PhysicsCommand> {
    vec![PhysicsCommand::InsertBody(
        BodyId(1),
        BodyDef {
            kind: BodyKind::Dynamic {
                mass: Fx::ONE,
                inertia: Fx::ONE,
                ccd: false,
                can_sleep: false,
            },
            pose: Pose::default(),
            velocity: Velocity {
                linear: Vec2Fx::ZERO,
                angular,
            },
        },
    )]
}

fn quarter_turn(angular: Fx) -> BodyState {
    let config = PhysicsConfig {
        gravity: Vec2Fx::ZERO,
        ..PhysicsConfig::default()
    };
    let mut world = backend(&config);
    world.step(&spinning(angular)).unwrap();
    for _ in 1..config.tick_hz / 4 {
        world.step(&[]).unwrap();
    }
    world.body(BodyId(1)).unwrap()
}

#[test]
fn one_turn_per_second_reaches_a_quarter_turn_within_one_angle_unit_per_tick() {
    let config = PhysicsConfig {
        gravity: Vec2Fx::ZERO,
        ..PhysicsConfig::default()
    };
    let ticks = config.tick_hz / 4;
    let state = quarter_turn(Fx::ONE);
    // Each tick truncates the turn into an integer number of Angle units, so the
    // accumulated error is below one Angle unit per tick.
    assert!(state.pose.rotation.0.abs_diff(QUARTER_TURN) <= ticks);

    let backward = quarter_turn(Fx::ONE.neg());
    let three_quarters = 0u32.wrapping_sub(QUARTER_TURN);
    assert!(backward.pose.rotation.0.abs_diff(three_quarters) <= ticks);
}

#[test]
fn equal_spin_runs_produce_identical_state() {
    let first = quarter_turn(Fx::ONE);
    let second = quarter_turn(Fx::ONE);
    assert_eq!(first.pose, second.pose);
    assert_eq!(first.velocity, second.velocity);
    assert_eq!(first.sleeping, second.sleeping);
}
