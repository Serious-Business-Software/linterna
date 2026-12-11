//! Test 8 (shapes and maps contract, fixed rule 12): `Park` and `Unpark` validate joint closure,
//! refuse static and keyed bodies, freeze every command a parked body cannot take, and round trip
//! on the scripted backend.

use physics::keyed::STREAM_BODY;
use physics::*;

fn u(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn at(x: i32, y: i32) -> Pose {
    Pose {
        position: WorldPos::from_units(Fx::from_int(x), Fx::from_int(y)),
        rotation: Angle(0),
    }
}

fn dynamic() -> BodyKind {
    BodyKind::Dynamic {
        mass: Fx::ONE,
        inertia: Fx::ONE,
        ccd: false,
        can_sleep: true,
    }
}

fn body(id: u64, kind: BodyKind, x: i32) -> PhysicsCommand {
    PhysicsCommand::InsertBody(
        BodyId(id),
        BodyDef {
            kind,
            pose: at(x, 0),
            velocity: Velocity::default(),
        },
    )
}

fn square(owner: u64) -> ColliderDef {
    ColliderDef {
        body: BodyId(owner),
        local_pose: LocalPose::default(),
        shape: ColliderShape::Convex(ConvexShape::Aabb {
            half_extents: u(1, 1),
        }),
        filter: CollisionFilter::ALL,
        material: Material::default(),
        kind: ColliderKind::Solid,
    }
}

fn joint(a: u64, b: u64) -> JointDef {
    JointDef {
        bodies: [BodyId(a), BodyId(b)],
        anchors: [u(0, 0), u(0, 0)],
        collide_connected: false,
        kind: JointKind::Distance {
            length: Fx::from_int(3),
        },
    }
}

/// Body 1 static, 2, 3 and 4 dynamic, 5 kinematic with a character mover; joints 1-2 (static
/// anchor) and 3-4. Tile maps live only on static bodies, which never park, so `EditTiles` on a
/// parked body cannot be built.
fn setup() -> Vec<PhysicsCommand> {
    use PhysicsCommand::*;
    vec![
        body(1, BodyKind::Static, 0),
        body(2, dynamic(), 3),
        body(3, dynamic(), 6),
        body(4, dynamic(), 9),
        body(5, BodyKind::Kinematic, 12),
        InsertCollider(ColliderId(2), square(2)),
        InsertCollider(ColliderId(3), square(3)),
        InsertCollider(ColliderId(5), square(5)),
        InsertJoint(JointId(1), joint(1, 2)),
        InsertJoint(JointId(2), joint(3, 4)),
    ]
}

fn stage(state: &CommandState, commands: &[PhysicsCommand]) -> Result<CommandState, PhysicsError> {
    Ok(state.stage(&PhysicsConfig::default(), commands)?.state)
}

fn refused(state: &CommandState, commands: &[PhysicsCommand]) -> bool {
    matches!(stage(state, commands), Err(PhysicsError::InvalidCommand(_)))
}

fn mover() -> CharacterMove {
    CharacterMove {
        collider: ColliderId(5),
        delta: u(1, 0),
        skin: Fx(1),
        min_ground_dot: Fx::ZERO,
        max_step_height: Fx::ZERO,
        min_step_depth: Fx::ZERO,
        snap_down: Fx::ZERO,
        drop_through: None,
    }
}

#[test]
fn parking_validates_and_freezes_commands() {
    use PhysicsCommand::*;
    let start = stage(&CommandState::default(), &setup()).unwrap();
    assert!(!start.is_extended());

    // A joint to a static body never blocks; a joint to a dynamic body needs both parked.
    let one = stage(&start, &[Park(BodyId(2))]).unwrap();
    assert!(one.is_parked(BodyId(2)) && one.is_extended());
    assert!(refused(&start, &[Park(BodyId(3))]));
    assert!(refused(&start, &[Park(BodyId(4))]));
    let pair = stage(&start, &[Park(BodyId(3)), Park(BodyId(4))]).unwrap();
    assert!(refused(&pair, &[Unpark(BodyId(3))]));
    let back = stage(&pair, &[Unpark(BodyId(4)), Unpark(BodyId(3))]).unwrap();
    assert!(!back.is_extended() && !back.is_parked(BodyId(3)));
    let twice = stage(&stage(&start, &[]).unwrap(), &[]).unwrap();
    assert_eq!(back.encode().unwrap(), twice.encode().unwrap());
    // Removing the joint first frees the body.
    assert!(stage(&start, &[RemoveJoint(JointId(2)), Park(BodyId(3))]).is_ok());

    // Static and keyed bodies are refused, as are double parks and unparks of unparked bodies.
    assert!(refused(&start, &[Park(BodyId(1))]));
    let keyed = BodyDef {
        kind: BodyKind::Kinematic,
        pose: at(0, -5),
        velocity: Velocity::default(),
    };
    assert!(refused(
        &start,
        &[InsertBody(STREAM_BODY, keyed), Park(STREAM_BODY)]
    ));
    assert!(refused(&one, &[Park(BodyId(2))]));
    assert!(refused(&start, &[Unpark(BodyId(2))]));
    assert!(matches!(
        stage(&start, &[Park(BodyId(9))]),
        Err(PhysicsError::MissingBody(BodyId(9)))
    ));
    let kinematic = stage(&start, &[Park(BodyId(5))]).unwrap();

    // Every forbidden command on a parked body rejects the batch.
    let parked = stage(&pair, &[Park(BodyId(2))]).unwrap();
    let forbidden = [
        SetVelocity(BodyId(2), Velocity::default()),
        ApplyImpulse {
            body: BodyId(2),
            linear: u(1, 0),
            angular: Fx::ZERO,
        },
        SetFilter(ColliderId(2), CollisionFilter::ALL),
        InsertCollider(ColliderId(9), square(2)),
        InsertJoint(JointId(9), joint(2, 4)),
        InsertJoint(JointId(9), joint(1, 3)),
    ];
    for command in forbidden {
        assert!(
            refused(&parked, std::slice::from_ref(&command)),
            "{command:?} was allowed"
        );
    }
    assert!(refused(
        &kinematic,
        &[SetKinematicTarget(BodyId(5), at(13, 0))]
    ));
    assert!(refused(&kinematic, &[MoveCharacter(mover())]));
    assert!(stage(&start, &[MoveCharacter(mover())]).is_ok());

    // Removals are allowed, and removing a parked body clears its park.
    let removed = stage(
        &parked,
        &[RemoveCollider(ColliderId(2)), RemoveJoint(JointId(1))],
    )
    .unwrap();
    assert!(removed.is_parked(BodyId(2)));
    let gone = stage(&parked, &[RemoveBody(BodyId(2))]).unwrap();
    assert!(!gone.is_parked(BodyId(2)));
    let all = stage(&parked, &[RemoveBody(BodyId(3)), RemoveBody(BodyId(4))]).unwrap();
    assert!(!all.is_parked(BodyId(3)) && !all.is_parked(BodyId(4)));
    // A parked body's commands are refused before parking only, never after unparking.
    assert!(
        stage(
            &parked,
            &[
                Unpark(BodyId(2)),
                SetVelocity(BodyId(2), Velocity::default())
            ]
        )
        .is_ok()
    );
    assert!(refused(
        &start,
        &[Park(BodyId(2)), SetVelocity(BodyId(2), Velocity::default())]
    ));

    // Parked sets encode under LNCX and round trip; a corrupted park is refused.
    let bytes = parked.encode().unwrap();
    assert_eq!(&bytes[..4], b"LNCX");
    let decoded = CommandState::decode(&bytes).unwrap();
    assert_eq!(decoded, parked);
    assert!((2..=4).all(|id| decoded.is_parked(BodyId(id))));
    let mut unjoined = bytes.clone();
    let tail = unjoined.len() - 8;
    unjoined[tail..].copy_from_slice(&5u64.to_le_bytes());
    assert_eq!(
        CommandState::decode(&unjoined),
        Err(PhysicsError::InvalidCheckpoint)
    );
    let mut static_park = bytes.clone();
    let first = static_park.len() - 24;
    static_park[first..first + 8].copy_from_slice(&1u64.to_le_bytes());
    assert_eq!(
        CommandState::decode(&static_park),
        Err(PhysicsError::InvalidCheckpoint)
    );

    // The scripted backend keeps a parked body exactly, whatever the tape says, and round trips.
    let config = PhysicsConfig::default();
    let id = BackendId::new("scripted-parking", 1, 1);
    let moved = BodyState {
        pose: at(40, 40),
        velocity: Velocity::default(),
        sleeping: false,
    };
    let factory = scripted::ScriptedFactory::new(
        id.clone(),
        vec![
            scripted::Frame {
                transitions: vec![scripted::Transition {
                    commands: setup(),
                    next: 1,
                }],
                ..Default::default()
            },
            scripted::Frame {
                transitions: vec![scripted::Transition {
                    commands: vec![Park(BodyId(2))],
                    next: 2,
                }],
                ..Default::default()
            },
            scripted::Frame {
                transitions: vec![scripted::Transition {
                    commands: vec![Unpark(BodyId(2))],
                    next: 3,
                }],
                bodies: vec![(BodyId(2), moved)],
                ..Default::default()
            },
            scripted::Frame {
                bodies: vec![(BodyId(2), moved)],
                ..Default::default()
            },
        ],
    )
    .unwrap();
    let mut world = factory.create(&id, &config).unwrap();
    world.step(&setup()).unwrap();
    let before = world.body(BodyId(2)).unwrap();
    assert!(!world.is_parked(BodyId(2)));
    world.step(&[Park(BodyId(2))]).unwrap();
    assert!(world.is_parked(BodyId(2)));
    assert_eq!(world.body(BodyId(2)).unwrap(), before);
    let snapshot = world.snapshot();
    assert_eq!(&snapshot[..4], b"LNPX");
    let mut restored = factory.create(&id, &config).unwrap();
    restored.restore(&snapshot).unwrap();
    assert!(restored.is_parked(BodyId(2)));
    assert_eq!(restored.snapshot(), snapshot);
    assert_eq!(restored.body(BodyId(2)).unwrap(), before);
    restored.step(&[Unpark(BodyId(2))]).unwrap();
    assert!(!restored.is_parked(BodyId(2)));
    assert_eq!(restored.body(BodyId(2)).unwrap(), moved);
    assert_eq!(&restored.snapshot()[..4], b"LNPH");
}
