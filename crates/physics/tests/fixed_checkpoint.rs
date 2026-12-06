use physics::*;

fn pose(x: i32, y: i32) -> Pose {
    Pose {
        position: WorldPos::from_units(Fx::from_int(x), Fx::from_int(y)),
        ..Pose::default()
    }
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

fn backend(config: &PhysicsConfig) -> Box<dyn PhysicsBackend> {
    let factory = FixedFactory::default();
    let id = factory.id().clone();
    let mut registry = Registry::default();
    registry.register(id.clone(), &factory).unwrap();
    registry.create(&id, config).unwrap()
}

#[test]
fn snapshot_carries_committed_body_state_beside_the_topology() {
    let config = PhysicsConfig::default();
    let mut world = backend(&config);
    world.step(&[dynamic(1, pose(0, 0))]).unwrap();
    let snapshot = world.snapshot();
    let frame = decode_checkpoint(world.id(), &config, &snapshot).unwrap();
    let topology = world.topology().unwrap().encode().unwrap();
    assert!(frame.state.len() > topology.len());
    assert_eq!(world.state_hash(), hash_checkpoint(&snapshot));
}

#[test]
fn checkpoint_restore_reproduces_integration_and_continuation() {
    let config = PhysicsConfig::default();
    let mut world = backend(&config);
    world
        .step(&[
            dynamic(1, pose(0, 0)),
            kinematic(2, pose(2, 0)),
            static_body(3, pose(-3, 3)),
        ])
        .unwrap();
    world
        .step(&[
            PhysicsCommand::SetVelocity(
                BodyId(1),
                Velocity {
                    linear: Vec2Fx::new(Fx::ONE, Fx::from_int(2)),
                    angular: Fx(3),
                },
            ),
            PhysicsCommand::SetKinematicTarget(BodyId(2), pose(1, -1)),
        ])
        .unwrap();
    let checkpoint = world.snapshot();
    let hash = world.state_hash();
    let mut restored = backend(&config);
    restored.restore(&checkpoint).unwrap();
    assert_eq!(restored.snapshot(), checkpoint);
    assert_eq!(restored.state_hash(), hash);
    for id in 1..=3 {
        assert_eq!(restored.body(BodyId(id)), world.body(BodyId(id)));
    }
    let batches = [
        vec![],
        vec![PhysicsCommand::SetKinematicTarget(BodyId(2), pose(0, -2))],
        vec![PhysicsCommand::ApplyImpulse {
            body: BodyId(1),
            linear: Vec2Fx::new(Fx::ZERO, Fx::ONE),
            angular: Fx::ZERO,
        }],
    ];
    for batch in batches {
        assert_eq!(world.step(&batch).unwrap(), restored.step(&batch).unwrap());
        assert_eq!(world.snapshot(), restored.snapshot());
        assert_eq!(world.state_hash(), restored.state_hash());
    }
}

#[test]
fn restore_rejects_a_truncated_or_changed_payload_without_partial_state() {
    let config = PhysicsConfig::default();
    let mut world = backend(&config);
    world.step(&[dynamic(1, pose(0, 0))]).unwrap();
    let good = world.snapshot();
    let before = world.body(BodyId(1));
    for bytes in [&good[..good.len() - 1], &good[..good.len() / 2]] {
        assert!(world.restore(bytes).is_err());
        assert_eq!(world.body(BodyId(1)), before);
        assert_eq!(world.snapshot(), good);
    }
    let mut changed = good.clone();
    let middle = changed.len() / 2;
    changed[middle] ^= 0xff;
    assert!(world.restore(&changed).is_err());
    assert_eq!(world.body(BodyId(1)), before);
    assert_eq!(world.snapshot(), good);
}
