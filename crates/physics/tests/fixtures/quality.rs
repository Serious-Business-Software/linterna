use super::common::*;
use physics::*;

const STACK_HEIGHT: u64 = 20;
const SETTLE_TICKS: u32 = 180;
const MEASURE_TICKS: u32 = 600;
const STACK_DRIFT: i64 = 512;
const STACK_PENETRATION: i64 = 256;
const STACK_SPEED_SQUARED: u64 = 128 * 128;
const JOINT_DRIFT: i64 = 512;
const JOINT_ANGLE_ERROR: u32 = 1 << 20;
const CHAIN_LENGTH: u64 = 10;
const CCD_SLOP: i64 = 256;
const GROUND_DOT_45: Fx = Fx(46_341);

fn box_shape() -> ConvexShape {
    let half = Fx(32_768);
    ConvexShape::Box {
        half_extents: Vec2Fx::new(half, half),
    }
}

pub fn stack() -> Case {
    let mut start = Step::new(stack_setup(2));
    start.frame.bodies = vec![(BodyId(2), view(pose(0, 0), Vec2Fx::ZERO, false))];
    let mut asleep = Step::new(vec![]);
    asleep.frame.bodies = vec![
        (BodyId(2), view(pose(0, 0), Vec2Fx::ZERO, true)),
        (BodyId(3), view(pose(0, 1), Vec2Fx::ZERO, true)),
    ];
    let mut wake = Step::new(vec![PhysicsCommand::ApplyImpulse {
        body: BodyId(2),
        linear: v(1, 0),
        angular: Fx::ZERO,
    }]);
    wake.frame.bodies = vec![(BodyId(3), view(pose(0, 1), Vec2Fx::ZERO, false))];
    let mut case = Case::new(vec![start, asleep, wake]);
    case.config.sleep.consecutive_ticks = 2;
    case.quality = verify_stack_quality;
    case
}

pub(super) fn stack_setup(height: u64) -> Vec<PhysicsCommand> {
    let mut setup = vec![
        body(1, BodyKind::Static, pose(0, -1)),
        attach(
            1,
            ConvexShape::Aabb {
                half_extents: Vec2Fx::new(Fx::from_int(8), Fx(32_768)),
            },
        ),
    ];
    for id in 2..=height + 1 {
        setup.push(body(id, dynamic(false), pose(0, id as i32 - 2)));
        setup.push(attach(id, box_shape()));
    }
    setup
}

fn verify_stack_quality(registry: &Registry<'_>, id: &BackendId) {
    if !registry
        .find(id)
        .unwrap()
        .supports(Capability::StackStability)
    {
        return;
    }
    let config = PhysicsConfig::default();
    let mut world = registry.create(id, &config).unwrap();
    world.step(&stack_setup(STACK_HEIGHT)).unwrap();
    for tick in 2..=MEASURE_TICKS {
        world.step(&[]).unwrap();
        if tick < SETTLE_TICKS {
            continue;
        }
        let mut previous_y = -65_536;
        for body in 2..=STACK_HEIGHT + 1 {
            let state = world.body(BodyId(body)).unwrap();
            let [x, y] = config.relative_raw(state.pose.position).unwrap();
            assert!(state.sleeping);
            assert!(x.abs() <= STACK_DRIFT);
            // Each contact below this box may rest up to the penetration bound deep.
            let sink = (body as i64 - 1) * STACK_PENETRATION;
            assert!((y - (body as i64 - 2) * 65_536).abs() <= STACK_DRIFT + sink);
            assert!(y - previous_y >= 65_536 - STACK_PENETRATION);
            assert!(state.velocity.linear.length_sq_raw() <= STACK_SPEED_SQUARED);
            assert!(state.velocity.angular.raw().abs() <= 128);
            previous_y = y;
        }
    }
    world
        .step(&[PhysicsCommand::ApplyImpulse {
            body: BodyId(2),
            linear: v(1, 0),
            angular: Fx::ZERO,
        }])
        .unwrap();
    assert!((2..=STACK_HEIGHT + 1).all(|body| !world.body(BodyId(body)).unwrap().sleeping));
}

fn joint_setup(kind: JointKind, collide_connected: bool) -> Vec<PhysicsCommand> {
    vec![
        body(1, BodyKind::Static, pose(0, 0)),
        body(2, dynamic(false), pose(1, 0)),
        attach(1, circle()),
        attach(2, circle()),
        PhysicsCommand::InsertJoint(
            JointId(1),
            JointDef {
                bodies: [BodyId(1), BodyId(2)],
                anchors: [v(1, 0), Vec2Fx::ZERO],
                collide_connected,
                kind,
            },
        ),
    ]
}

fn kinds() -> [JointKind; 4] {
    [
        JointKind::Distance { length: Fx::ONE },
        JointKind::Revolute,
        JointKind::Prismatic {
            local_axis_a: v(1, 0),
            reference_angle: Angle(0),
            travel: Some([Fx::ZERO, Fx::ONE]),
        },
        JointKind::Weld {
            reference_angle: Angle(0),
        },
    ]
}

pub fn joints() -> Case {
    let mut commands = joint_setup(JointKind::Revolute, false);
    for (offset, kind) in kinds().into_iter().enumerate() {
        let id = offset as u64 + 2;
        commands.push(PhysicsCommand::InsertJoint(
            JointId(id),
            JointDef {
                bodies: [BodyId(1), BodyId(2)],
                anchors: [v(1, 0), Vec2Fx::ZERO],
                collide_connected: id.is_multiple_of(2),
                kind,
            },
        ));
    }
    let mut loaded = Step::new(vec![PhysicsCommand::ApplyImpulse {
        body: BodyId(2),
        linear: v(1, 0),
        angular: Fx::ONE,
    }]);
    loaded.frame.bodies = vec![(BodyId(1), view(pose(0, 0), Vec2Fx::ZERO, false))];
    let mut case = Case::new(vec![Step::new(commands), loaded]);
    case.quality = verify_joint_quality;
    case
}

fn verify_joint_quality(registry: &Registry<'_>, id: &BackendId) {
    if !registry.find(id).unwrap().supports(Capability::JointLoad) {
        return;
    }
    let config = PhysicsConfig::default();
    for kind in kinds() {
        let mut world = registry.create(id, &config).unwrap();
        let mut setup = joint_setup(kind, false);
        if matches!(kind, JointKind::Distance { .. })
            && let Some(PhysicsCommand::InsertJoint(_, joint)) = setup.last_mut()
        {
            joint.anchors[0] = Vec2Fx::ZERO;
        }
        world.step(&setup).unwrap();
        world
            .step(&[PhysicsCommand::ApplyImpulse {
                body: BodyId(2),
                linear: v(3, 1),
                angular: Fx::ONE,
            }])
            .unwrap();
        let mut max_slide = 0;
        let mut max_turn = 0;
        for _ in 0..120 {
            world.step(&[]).unwrap();
            let state = world.body(BodyId(2)).unwrap();
            let [x, y] = config.relative_raw(state.pose.position).unwrap();
            let angle = state.pose.rotation.0;
            max_slide = max_slide.max(x - 65_536);
            max_turn = max_turn.max(angle.min(angle.wrapping_neg()));
            if matches!(kind, JointKind::Distance { .. }) {
                let radius = i64::from(Vec2Fx::new(Fx(x as i32), Fx(y as i32)).length_raw());
                assert!((radius - 65_536).abs() <= JOINT_DRIFT);
            } else {
                assert!(y.abs() <= JOINT_DRIFT);
                let max_x = if matches!(kind, JointKind::Prismatic { .. }) {
                    131_072
                } else {
                    65_536
                };
                assert!((65_536 - JOINT_DRIFT..=max_x + JOINT_DRIFT).contains(&x));
            }
            if matches!(kind, JointKind::Weld { .. } | JointKind::Prismatic { .. }) {
                assert!(angle.min(angle.wrapping_neg()) <= JOINT_ANGLE_ERROR);
            }
        }
        match kind {
            JointKind::Revolute => assert!(max_turn > JOINT_ANGLE_ERROR),
            JointKind::Prismatic { .. } => assert!(max_slide > JOINT_DRIFT),
            _ => (),
        }
    }
    verify_connected_contacts(registry, id);
    let mut world = registry.create(id, &config).unwrap();
    let mut setup = vec![body(1, BodyKind::Static, pose(0, 0))];
    for link in 1..=CHAIN_LENGTH {
        setup.extend([
            body(link + 1, dynamic(false), pose(0, -(link as i32))),
            attach(link + 1, circle()),
            PhysicsCommand::InsertJoint(
                JointId(link),
                JointDef {
                    bodies: [BodyId(link), BodyId(link + 1)],
                    anchors: [Vec2Fx::ZERO, v(0, 1)],
                    collide_connected: false,
                    kind: JointKind::Revolute,
                },
            ),
        ]);
    }
    world.step(&setup).unwrap();
    for _ in 0..SETTLE_TICKS {
        world.step(&[]).unwrap();
    }
    let [x, y] = config
        .relative_raw(world.body(BodyId(CHAIN_LENGTH + 1)).unwrap().pose.position)
        .unwrap();
    assert!(x.abs() <= JOINT_DRIFT);
    assert!((y + CHAIN_LENGTH as i64 * 65_536).abs() <= JOINT_DRIFT * CHAIN_LENGTH as i64);
}

fn verify_connected_contacts(registry: &Registry<'_>, id: &BackendId) {
    let config = PhysicsConfig {
        gravity: Vec2Fx::ZERO,
        ..PhysicsConfig::default()
    };
    for collide_connected in [false, true] {
        let mut world = registry.create(id, &config).unwrap();
        let setup = vec![
            body(1, BodyKind::Static, pose(0, 0)),
            body(
                2,
                dynamic(false),
                Pose {
                    position: place(Fx(49_152), Fx::ZERO),
                    ..Pose::default()
                },
            ),
            attach(1, circle()),
            attach(2, circle()),
            PhysicsCommand::InsertJoint(
                JointId(1),
                JointDef {
                    bodies: [BodyId(1), BodyId(2)],
                    anchors: [Vec2Fx::ZERO; 2],
                    collide_connected,
                    kind: JointKind::Prismatic {
                        local_axis_a: v(1, 0),
                        reference_angle: Angle(0),
                        travel: None,
                    },
                },
            ),
        ];
        world.step(&setup).unwrap();
        for _ in 0..60 {
            world.step(&[]).unwrap();
        }
        let [x, _] = config
            .relative_raw(world.body(BodyId(2)).unwrap().pose.position)
            .unwrap();
        if collide_connected {
            assert!(x >= 65_536 - JOINT_DRIFT);
        } else {
            assert!((x - 49_152).abs() <= JOINT_DRIFT);
        }
    }
}

fn ccd_setup() -> Vec<PhysicsCommand> {
    let wall = TileCoord { x: 1, y: 0 };
    vec![
        body(1, BodyKind::Static, pose(0, 0)),
        tile_map(1, wall, [1, 1], vec![wall]),
        body(
            2,
            dynamic(true),
            Pose {
                position: place(Fx::ZERO, Fx(32_768)),
                ..Pose::default()
            },
        ),
        attach(2, ConvexShape::Circle { radius: Fx(8192) }),
    ]
}

fn bullet() -> PhysicsCommand {
    PhysicsCommand::SetVelocity(
        BodyId(2),
        Velocity {
            linear: v(120, 0),
            angular: Fx::ZERO,
        },
    )
}

pub fn ccd() -> Case {
    let mut shot = Step::new(vec![bullet()]);
    shot.frame.bodies = vec![(BodyId(1), view(pose(0, 0), Vec2Fx::ZERO, false))];
    let mut case = Case::new(vec![Step::new(ccd_setup()), shot]);
    case.quality = verify_ccd_quality;
    case
}

fn verify_ccd_quality(registry: &Registry<'_>, id: &BackendId) {
    if !registry.find(id).unwrap().supports(Capability::CcdMotion) {
        return;
    }
    let config = PhysicsConfig {
        gravity: Vec2Fx::ZERO,
        ..PhysicsConfig::default()
    };
    let mut world = registry.create(id, &config).unwrap();
    world.step(&ccd_setup()).unwrap();
    world.step(&[bullet()]).unwrap();
    let [x, _] = config
        .relative_raw(world.body(BodyId(2)).unwrap().pose.position)
        .unwrap();
    assert!((0..=65_536 - 8192 + CCD_SLOP).contains(&x));
    for other in [dynamic(true), BodyKind::Kinematic] {
        let mut world = registry.create(id, &config).unwrap();
        world
            .step(&[
                body(1, dynamic(true), pose(-1, 0)),
                body(2, other, pose(1, 0)),
                attach(1, circle()),
                attach(2, circle()),
            ])
            .unwrap();
        let motion = match other {
            BodyKind::Kinematic => PhysicsCommand::SetKinematicTarget(BodyId(2), pose(-1, 0)),
            _ => PhysicsCommand::SetVelocity(
                BodyId(2),
                Velocity {
                    linear: v(-120, 0),
                    angular: Fx::ZERO,
                },
            ),
        };
        world
            .step(&[
                PhysicsCommand::SetVelocity(
                    BodyId(1),
                    Velocity {
                        linear: v(120, 0),
                        angular: Fx::ZERO,
                    },
                ),
                motion,
            ])
            .unwrap();
        let x = |id| {
            config
                .relative_raw(world.body(BodyId(id)).unwrap().pose.position)
                .unwrap()[0]
        };
        assert!(x(2) - x(1) >= 65_536 - CCD_SLOP);
    }
    verify_rotation_and_exhaustion(registry, id, &config);
}

fn verify_rotation_and_exhaustion(registry: &Registry<'_>, id: &BackendId, config: &PhysicsConfig) {
    let mut angular = registry.create(id, config).unwrap();
    let ceiling = TileCoord { x: 0, y: 1 };
    angular
        .step(&[
            body(1, BodyKind::Static, pose(0, 0)),
            tile_map(1, ceiling, [1, 1], vec![ceiling]),
            body(2, dynamic(true), pose(0, 0)),
            attach(
                2,
                ConvexShape::Box {
                    half_extents: Vec2Fx::new(Fx(98_304), Fx(4096)),
                },
            ),
        ])
        .unwrap();
    angular
        .step(&[PhysicsCommand::SetVelocity(
            BodyId(2),
            Velocity {
                linear: Vec2Fx::ZERO,
                angular: Fx::from_int(15),
            },
        )])
        .unwrap();
    let hit = angular.body(BodyId(2)).unwrap();
    assert!(
        hit.pose
            != (Pose {
                rotation: Angle(1 << 30),
                ..Pose::default()
            })
    );

    let mut budget = config.clone();
    budget.solver.ccd_budget = 1;
    let mut world = registry.create(id, &budget).unwrap();
    world
        .step(&[
            body(1, dynamic(true), pose(-1, 0)),
            body(2, BodyKind::Kinematic, pose(1, 0)),
            body(3, BodyKind::Kinematic, pose(1, 0)),
            attach(1, circle()),
            attach(2, circle()),
            attach(3, circle()),
        ])
        .unwrap();
    let exhausted = world
        .step(&[
            PhysicsCommand::SetVelocity(
                BodyId(1),
                Velocity {
                    linear: v(120, 0),
                    angular: Fx::ZERO,
                },
            ),
            PhysicsCommand::SetKinematicTarget(BodyId(2), pose(-1, 0)),
            PhysicsCommand::SetKinematicTarget(BodyId(3), pose(-1, 0)),
        ])
        .unwrap();
    assert!(!exhausted.ccd_clamped.is_empty());
    assert!(exhausted.ccd_clamped.windows(2).all(|ids| ids[0] < ids[1]));
    let x = |id| {
        budget
            .relative_raw(world.body(BodyId(id)).unwrap().pose.position)
            .unwrap()[0]
    };
    assert!(x(2) - x(1) >= 65_536 - CCD_SLOP);
    assert!(x(3) - x(1) >= 65_536 - CCD_SLOP);
}

pub fn movement(delta: Vec2Fx, drop_through: Option<ColliderId>) -> CharacterMove {
    CharacterMove {
        collider: ColliderId(2),
        delta,
        skin: Fx(128),
        min_ground_dot: GROUND_DOT_45,
        max_step_height: Fx(32_768),
        min_step_depth: Fx(16_384),
        snap_down: Fx(8192),
        drop_through,
    }
}

pub fn character() -> Case {
    let platform = ColliderDef {
        kind: ColliderKind::OneWay {
            local_normal: v(0, 1),
        },
        ..collider(
            1,
            ConvexShape::Box {
                half_extents: Vec2Fx::new(Fx::from_int(2), Fx(8192)),
            },
        )
    };
    let setup = Step::new(vec![
        body(1, BodyKind::Static, pose(0, 0)),
        body(2, BodyKind::Kinematic, pose(0, -1)),
        PhysicsCommand::InsertCollider(ColliderId(1), platform),
        attach(2, circle()),
    ]);
    let mut rise = Step::new(vec![PhysicsCommand::MoveCharacter(movement(v(0, 2), None))]);
    rise.frame.characters = vec![CharacterResult {
        collider: ColliderId(2),
        moved: v(0, 2),
        ground: None,
    }];
    let mut land = Step::new(vec![PhysicsCommand::MoveCharacter(movement(
        v(0, -1),
        None,
    ))]);
    land.frame.characters = vec![CharacterResult {
        collider: ColliderId(2),
        moved: Vec2Fx::new(Fx::ZERO, Fx(-24_448)),
        ground: Some(GroundHit {
            collider: ColliderId(1),
            normal: v(0, 1),
        }),
    }];
    let mut drop = Step::new(vec![PhysicsCommand::MoveCharacter(movement(
        v(0, -1),
        Some(ColliderId(1)),
    ))]);
    drop.frame.characters = vec![CharacterResult {
        collider: ColliderId(2),
        moved: v(0, -1),
        ground: None,
    }];
    let mut case = Case::new(vec![setup, rise, land, drop]);
    case.quality = verify_character_quality;
    case
}

fn verify_character_quality(registry: &Registry<'_>, id: &BackendId) {
    if !registry
        .find(id)
        .unwrap()
        .supports(Capability::CharacterTraversal)
    {
        return;
    }
    let config = PhysicsConfig {
        gravity: Vec2Fx::ZERO,
        ..PhysicsConfig::default()
    };
    for allowed in [true, false] {
        let mut world = registry.create(id, &config).unwrap();
        world
            .step(&[
                body(1, BodyKind::Static, pose(0, 0)),
                body(2, BodyKind::Kinematic, pose(2, 3)),
                attach(
                    1,
                    ConvexShape::Polygon {
                        vertices: vec![v(0, 0), v(4, 0), v(4, 4)],
                    },
                ),
                attach(2, circle()),
            ])
            .unwrap();
        let result = world
            .step(&[PhysicsCommand::MoveCharacter(CharacterMove {
                min_ground_dot: Fx(GROUND_DOT_45.0 + if allowed { -128 } else { 128 }),
                ..movement(Vec2Fx::new(Fx::ZERO, Fx(-32_768)), None)
            })])
            .unwrap();
        assert_eq!(result.characters[0].ground.is_some(), allowed);
    }
    for (enough_depth, clear) in [(true, true), (false, true), (true, false)] {
        let mut world = registry.create(id, &config).unwrap();
        let half_width = Fx(if enough_depth { 65_536 } else { 4096 });
        let mut floor = collider(
            1,
            ConvexShape::Box {
                half_extents: Vec2Fx::new(Fx::from_int(8), Fx(32_768)),
            },
        );
        floor.local_pose.offset = v(0, -1);
        let mut step = collider(
            1,
            ConvexShape::Box {
                half_extents: Vec2Fx::new(half_width, Fx(16_384)),
            },
        );
        step.local_pose.offset = Vec2Fx::new(Fx::from_int(2), Fx(-16_384));
        let mut setup = vec![
            body(1, BodyKind::Static, pose(0, 0)),
            body(
                2,
                BodyKind::Kinematic,
                Pose {
                    position: place(Fx::ZERO, Fx(128)),
                    ..Pose::default()
                },
            ),
            PhysicsCommand::InsertCollider(ColliderId(1), floor),
            attach(2, circle()),
            PhysicsCommand::InsertCollider(ColliderId(3), step),
        ];
        if !clear {
            let mut ceiling = collider(
                1,
                ConvexShape::Box {
                    half_extents: Vec2Fx::new(Fx::from_int(4), Fx(4096)),
                },
            );
            ceiling.local_pose.offset.y = Fx(49_152);
            setup.push(PhysicsCommand::InsertCollider(ColliderId(4), ceiling));
        }
        world.step(&setup).unwrap();
        let result = world
            .step(&[PhysicsCommand::MoveCharacter(movement(v(2, 0), None))])
            .unwrap();
        let moved = result.characters[0].moved;
        if enough_depth && clear {
            assert!(moved.x.0 >= 131_072 - 256);
            assert!((moved.y.0 - 32_768).abs() <= 256);
        } else {
            assert!(moved.x.0 < 131_072 - 256);
        }
    }
    verify_support_motion(registry, id, &config);
}

fn verify_support_motion(registry: &Registry<'_>, id: &BackendId, config: &PhysicsConfig) {
    let flat = ConvexShape::Box {
        half_extents: Vec2Fx::new(Fx::from_int(2), Fx(32_768)),
    };
    let mut world = registry.create(id, config).unwrap();
    world
        .step(&[
            body(1, BodyKind::Kinematic, pose(0, -1)),
            body(
                2,
                BodyKind::Kinematic,
                Pose {
                    position: place(Fx::ZERO, Fx(128)),
                    ..Pose::default()
                },
            ),
            body(3, dynamic(false), pose(1, 0)),
            attach(1, flat.clone()),
            attach(2, circle()),
            attach(3, circle()),
        ])
        .unwrap();
    let ground = world
        .step(&[PhysicsCommand::MoveCharacter(movement(Vec2Fx::ZERO, None))])
        .unwrap();
    assert_eq!(ground.characters[0].ground.unwrap().collider, ColliderId(1));
    let carried = world
        .step(&[
            PhysicsCommand::SetKinematicTarget(BodyId(1), pose(1, -1)),
            PhysicsCommand::MoveCharacter(movement(v(1, 0), None)),
        ])
        .unwrap();
    assert!(carried.characters[0].moved.x.0 >= 65_536 - 256);
    assert!(
        config
            .relative_raw(world.body(BodyId(3)).unwrap().pose.position)
            .unwrap()[0]
            > 65_536
    );

    for upward in [false, true] {
        let mut world = registry.create(id, config).unwrap();
        let upper = ConvexShape::Box {
            half_extents: Vec2Fx::new(Fx::ONE, Fx(32_768)),
        };
        world
            .step(&[
                body(1, BodyKind::Static, pose(0, -1)),
                body(
                    2,
                    BodyKind::Kinematic,
                    Pose {
                        position: place(Fx::ZERO, Fx(128)),
                        ..Pose::default()
                    },
                ),
                body(
                    3,
                    BodyKind::Static,
                    Pose {
                        position: place(Fx::from_int(3), Fx(-71_680)),
                        ..Pose::default()
                    },
                ),
                attach(1, upper),
                attach(2, circle()),
                attach(3, flat.clone()),
            ])
            .unwrap();
        let result = world
            .step(&[PhysicsCommand::MoveCharacter(movement(
                Vec2Fx::new(Fx::from_int(2), Fx(if upward { 4096 } else { 0 })),
                None,
            ))])
            .unwrap();
        if upward {
            assert!(result.characters[0].ground.is_none());
            assert!(result.characters[0].moved.y.0 > 0);
        } else {
            assert_eq!(result.characters[0].ground.unwrap().collider, ColliderId(3));
            assert!((result.characters[0].moved.y.0 + 6144).abs() <= 256);
        }
    }
}
