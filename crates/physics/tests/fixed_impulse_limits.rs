use physics::*;

const IMPULSE: i32 = 3_840;
const LIGHT_IMPULSE: i32 = 32_768;
const WRAPPING_IMPULSES: usize = 18;

fn backend(config: &PhysicsConfig) -> Box<dyn PhysicsBackend> {
    let factory = FixedFactory::default();
    let id = factory.id().clone();
    let mut registry = Registry::default();
    registry.register(id.clone(), &factory).unwrap();
    registry.create(&id, config).unwrap()
}

fn light_body() -> PhysicsCommand {
    PhysicsCommand::InsertBody(
        BodyId(1),
        BodyDef {
            kind: BodyKind::Dynamic {
                mass: Fx(1),
                inertia: Fx::ONE,
                ccd: false,
                can_sleep: false,
            },
            pose: Pose::default(),
            velocity: Velocity::default(),
        },
    )
}

fn world() -> Box<dyn PhysicsBackend> {
    let config = PhysicsConfig {
        gravity: Vec2Fx::ZERO,
        ..PhysicsConfig::default()
    };
    let mut world = backend(&config);
    world.step(&[light_body()]).unwrap();
    world
}

fn assert_unchanged(world: &dyn PhysicsBackend, snapshot: &[u8], state: BodyState) {
    assert_eq!(world.snapshot(), snapshot);
    assert_eq!(world.body(BodyId(1)), Some(state));
    assert_eq!(world.topology().unwrap().tick(), 1);
}

#[test]
fn a_large_impulse_on_a_light_body_is_rejected_atomically() {
    let mut world = world();
    let snapshot = world.snapshot();
    let state = world.body(BodyId(1)).unwrap();
    let result = world.step(&[PhysicsCommand::ApplyImpulse {
        body: BodyId(1),
        linear: Vec2Fx::new(Fx(LIGHT_IMPULSE), Fx::ZERO),
        angular: Fx::ZERO,
    }]);
    assert!(matches!(
        result,
        Err(PhysicsError::LimitExceeded("impulse velocity"))
    ));
    assert_unchanged(world.as_ref(), &snapshot, state);
}

#[test]
fn impulses_that_accumulate_past_i32_are_rejected_atomically() {
    let mut world = world();
    let snapshot = world.snapshot();
    let state = world.body(BodyId(1)).unwrap();
    let commands: Vec<_> = (0..WRAPPING_IMPULSES)
        .map(|_| PhysicsCommand::ApplyImpulse {
            body: BodyId(1),
            linear: Vec2Fx::new(Fx(IMPULSE), Fx::ZERO),
            angular: Fx::ZERO,
        })
        .collect();
    let result = world.step(&commands);
    assert!(result.is_err());
    assert_unchanged(world.as_ref(), &snapshot, state);
}
