use super::common::*;
use super::quality::movement;
use physics::scripted::{Frame, ScriptedFactory, Transition};
use physics::*;

pub fn invalid() -> Case {
    let origin = WorldPos {
        chunk: [1_000_000, -1_000_000],
        local: [Fx(36), Fx(12)],
    };
    let nearby = Pose {
        position: WorldPos {
            local: [Fx(37), Fx(12)],
            ..origin
        },
        rotation: Angle(0),
    };
    let mut step = Step::new(vec![body(1, BodyKind::Static, nearby), attach(1, circle())]);
    step.rejected = vec![
        vec![body(1, dynamic(false), Pose::default())],
        vec![body(
            1,
            BodyKind::Dynamic {
                mass: Fx::ZERO,
                inertia: Fx::ONE,
                ccd: false,
                can_sleep: false,
            },
            nearby,
        )],
        vec![
            body(1, BodyKind::Static, nearby),
            attach(
                1,
                ConvexShape::Polygon {
                    vertices: vec![v(0, 0), v(0, 1), v(1, 0)],
                },
            ),
        ],
    ];
    step.frame.bodies = vec![(BodyId(1), view(nearby, Vec2Fx::ZERO, false))];
    step.frame.queries = vec![(
        ray(nearby.position, Vec2Fx::ZERO),
        Some(hit(1, Fx::ZERO, None)),
    )];
    let mut case = Case::new(vec![step]);
    case.config.origin = origin;
    case.quality = restore_rejects_bad_inputs;
    case
}

fn restore_rejects_bad_inputs(registry: &Registry<'_>, id: &BackendId) {
    let case = invalid();
    let mut world = registry.create(id, &case.config).unwrap();
    world.step(&case.steps[0].commands).unwrap();
    let original = world.snapshot();
    let hash = world.state_hash();
    let mut config = case.config.clone();
    config.solver.iterations += 1;
    let wrong_config = registry.create(id, &config).unwrap().snapshot();
    for invalid in [&original[..original.len() - 1], &wrong_config] {
        assert!(world.restore(invalid).is_err());
        assert_eq!(world.snapshot(), original);
        assert_eq!(world.state_hash(), hash);
    }
    assert!(
        world
            .raycast(case.config.origin, v(512, 0), filter())
            .is_err()
    );
}

pub fn debug() -> Case {
    let mut tick = Step::new(vec![
        body(1, BodyKind::Static, pose(0, 0)),
        attach(1, circle()),
        body(2, dynamic(false), pose(0, 1)),
        attach(2, circle()),
        PhysicsCommand::InsertJoint(
            JointId(1),
            JointDef {
                bodies: [BodyId(1), BodyId(2)],
                anchors: [Vec2Fx::ZERO; 2],
                collide_connected: true,
                kind: JointKind::Distance { length: Fx::ONE },
            },
        ),
    ]);
    tick.frame.queries = vec![(
        ray(pose(0, 0).position, Vec2Fx::ZERO),
        Some(hit(1, Fx::ZERO, None)),
    )];
    for kind in [
        // Contact and Sleeping segments depend on solver state a correct backend need not have at tick 1
        // (sleep needs `consecutive_ticks` at rest); the stack scene covers them once a solver lands.
        DebugKind::Shape,
        DebugKind::Bounds,
        DebugKind::Joint,
    ] {
        tick.frame.debug.push(DebugSegment {
            start: pose(0, 0).position,
            end: pose(1, 0).position,
            kind,
        });
    }
    Case::new(vec![tick, Step::new(vec![])])
}

fn rollback_setup() -> Vec<PhysicsCommand> {
    vec![
        body(1, BodyKind::Static, pose(0, -1)),
        body(2, dynamic(false), pose(0, 0)),
        body(3, dynamic(true), pose(0, 1)),
        body(4, BodyKind::Kinematic, pose(0, 2)),
        attach(1, circle()),
        attach(2, circle()),
        attach(3, circle()),
        attach(4, circle()),
        PhysicsCommand::InsertCollider(
            ColliderId(5),
            ColliderDef {
                kind: ColliderKind::Sensor,
                ..collider(
                    1,
                    ConvexShape::Circle {
                        radius: Fx::from_int(2),
                    },
                )
            },
        ),
        PhysicsCommand::InsertJoint(
            JointId(1),
            JointDef {
                bodies: [BodyId(2), BodyId(3)],
                anchors: [Vec2Fx::ZERO; 2],
                collide_connected: false,
                kind: JointKind::Distance { length: Fx::ONE },
            },
        ),
    ]
}

fn continuation(dx: i32) -> Vec<PhysicsCommand> {
    vec![
        body(5, dynamic(false), pose(10, 2)),
        PhysicsCommand::RemoveCollider(ColliderId(5)),
        PhysicsCommand::MoveCharacter(CharacterMove {
            collider: ColliderId(4),
            ..movement(v(dx, 0), None)
        }),
    ]
}

fn rollback_frame(dx: i32) -> Frame {
    Frame {
        sensors: vec![event(2, 5, SensorEdge::Exit), event(3, 5, SensorEdge::Exit)],
        characters: vec![CharacterResult {
            collider: ColliderId(4),
            moved: v(dx, 0),
            ground: None,
        }],
        ccd_clamped: vec![BodyId(3)],
        ..Frame::default()
    }
}

pub fn scripted_rollback() {
    let id = BackendId::new("scripted-rollback", 1, 1);
    let config = PhysicsConfig {
        gravity: Vec2Fx::ZERO,
        ..PhysicsConfig::default()
    };
    let frames = vec![
        Frame {
            transitions: vec![Transition {
                commands: rollback_setup(),
                next: 1,
            }],
            ..Frame::default()
        },
        Frame {
            sensors: vec![
                event(2, 5, SensorEdge::Enter),
                event(3, 5, SensorEdge::Enter),
            ],
            transitions: vec![Transition {
                commands: vec![],
                next: 2,
            }],
            ..Frame::default()
        },
        Frame {
            bodies: vec![
                (BodyId(2), view(pose(0, 0), Vec2Fx::ZERO, true)),
                (BodyId(3), view(pose(0, 1), Vec2Fx::ZERO, true)),
            ],
            transitions: vec![
                Transition {
                    commands: continuation(1),
                    next: 3,
                },
                Transition {
                    commands: continuation(-1),
                    next: 4,
                },
            ],
            ..Frame::default()
        },
        Frame {
            transitions: vec![Transition {
                commands: vec![],
                next: 5,
            }],
            ..rollback_frame(1)
        },
        Frame {
            transitions: vec![Transition {
                commands: vec![],
                next: 6,
            }],
            ..rollback_frame(-1)
        },
        Frame::default(),
        Frame::default(),
    ];
    let factory = ScriptedFactory::new(id.clone(), frames).unwrap();
    let mut registry = Registry::default();
    registry.register(id, &factory).unwrap();
    verify_rollback(&registry, &config);
}

pub fn verify_rollback(registry: &Registry<'_>, config: &PhysicsConfig) {
    for id in registry.ids() {
        let mut uninterrupted = registry.create(id, config).unwrap();
        uninterrupted.step(&rollback_setup()).unwrap();
        let resting = uninterrupted.step(&[]).unwrap();
        assert_eq!(resting.tick, 2);
        let checkpoint = uninterrupted.snapshot();
        let hash = uninterrupted.state_hash();
        let mut restored = registry.create(id, config).unwrap();
        restored.restore(&checkpoint).unwrap();
        assert_eq!(restored.state_hash(), hash);
        let a = uninterrupted.step(&continuation(1)).unwrap();
        assert_eq!(a, restored.step(&continuation(1)).unwrap());
        assert_eq!(uninterrupted.snapshot(), restored.snapshot());
        assert_eq!(uninterrupted.state_hash(), restored.state_hash());
        assert_eq!(
            uninterrupted.step(&[]).unwrap(),
            restored.step(&[]).unwrap()
        );
        assert_eq!(uninterrupted.snapshot(), restored.snapshot());
        restored.restore(&checkpoint).unwrap();
        let mut fresh_branch = registry.create(id, config).unwrap();
        fresh_branch.step(&rollback_setup()).unwrap();
        fresh_branch.step(&[]).unwrap();
        let corrected = restored.step(&continuation(-1)).unwrap();
        assert_eq!(fresh_branch.step(&continuation(-1)).unwrap(), corrected);
        assert_eq!(fresh_branch.snapshot(), restored.snapshot());
        assert_eq!(fresh_branch.step(&[]).unwrap(), restored.step(&[]).unwrap());
        assert_eq!(fresh_branch.snapshot(), restored.snapshot());
        assert_ne!(restored.state_hash(), uninterrupted.state_hash());
        assert_eq!(restored.body(BodyId(5)), fresh_branch.body(BodyId(5)));
    }
}

/// Checkpoints a loaded stack mid-settle under gravity and requires the restored world to match the original on
/// every tick through the sleep window, so contact, warm-start and sleep state must all be in the checkpoint.
pub fn verify_rollback_under_load(registry: &Registry<'_>) {
    let config = PhysicsConfig::default();
    let window = config.sleep.consecutive_ticks + 10;
    for id in registry.ids() {
        if !registry
            .find(id)
            .unwrap()
            .supports(Capability::StackStability)
        {
            continue;
        }
        let mut original = registry.create(id, &config).unwrap();
        original.step(&super::quality::stack_setup(5)).unwrap();
        for _ in 0..10 {
            original.step(&[]).unwrap();
        }
        let checkpoint = original.snapshot();
        let mut restored = registry.create(id, &config).unwrap();
        restored.restore(&checkpoint).unwrap();
        for _ in 0..window {
            assert_eq!(original.step(&[]).unwrap(), restored.step(&[]).unwrap());
            assert_eq!(original.snapshot(), restored.snapshot());
        }
        assert!(original.body(BodyId(6)).unwrap().sleeping);
    }
}
