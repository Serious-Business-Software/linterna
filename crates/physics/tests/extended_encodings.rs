//! Edges and chains encode under the extended magics `LNCX` and `LNPX`, legacy states keep `LNCS`
//! and `LNPH`, and the `LNFX` solver payload round trips segment features and parked flags
//! (shapes and maps contract, fixed rule 17).

use physics::solver_codec::{BodyRow, Feature, SolverPayload, decode_lnfx, encode_lnfx};
use physics::*;
use std::collections::BTreeMap;
use std::sync::Arc;

fn u(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn body(id: u64, kind: BodyKind) -> PhysicsCommand {
    PhysicsCommand::InsertBody(
        BodyId(id),
        BodyDef {
            kind,
            pose: Pose {
                position: WorldPos::from_units(Fx::from_int(id as i32), Fx::ZERO),
                rotation: Angle(0),
            },
            velocity: Velocity::default(),
        },
    )
}

fn collider(id: u64, body: u64, shape: ColliderShape) -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        ColliderId(id),
        ColliderDef {
            body: BodyId(body),
            local_pose: LocalPose::default(),
            shape,
            filter: CollisionFilter::ALL,
            material: Material::default(),
            kind: ColliderKind::Solid,
        },
    )
}

fn staged(commands: &[PhysicsCommand]) -> CommandState {
    CommandState::default()
        .stage(&PhysicsConfig::default(), commands)
        .unwrap()
        .state
}

fn legacy() -> CommandState {
    staged(&[
        body(1, BodyKind::Static),
        collider(
            1,
            1,
            ColliderShape::Convex(ConvexShape::Circle { radius: Fx::ONE }),
        ),
    ])
}

fn extended() -> CommandState {
    staged(&[
        body(1, BodyKind::Static),
        body(2, BodyKind::Kinematic),
        collider(
            1,
            1,
            ColliderShape::Convex(ConvexShape::Circle { radius: Fx::ONE }),
        ),
        collider(
            2,
            1,
            ColliderShape::Edge(EdgeShape {
                a: u(0, 0),
                b: u(5, 1),
                ghost: [Some(u(-5, 0)), None],
                sided: Sidedness::One,
            }),
        ),
        collider(
            3,
            2,
            ColliderShape::Chain(ChainShape {
                points: Arc::from(vec![u(0, 0), u(4, 0), u(4, 4), u(0, 4)]),
                closed: true,
                ghost: [None, None],
                sided: Sidedness::One,
                first_segment: 7,
            }),
        ),
        collider(
            4,
            2,
            ColliderShape::Chain(ChainShape {
                points: Arc::from(vec![u(0, 0), u(4, 2), u(8, 2)]),
                closed: false,
                ghost: [None, None],
                sided: Sidedness::Two,
                first_segment: 0,
            }),
        ),
    ])
}

fn header(bytes: &[u8]) -> (&[u8], u32) {
    (
        &bytes[..4],
        u32::from_le_bytes(bytes[4..8].try_into().unwrap()),
    )
}

fn with_version(bytes: &[u8], version: u32) -> Vec<u8> {
    let mut copy = bytes.to_vec();
    copy[4..8].copy_from_slice(&version.to_le_bytes());
    copy
}

fn flipped(bytes: &[u8]) -> Vec<u8> {
    let mut copy = bytes.to_vec();
    copy[0] ^= 0xff;
    copy
}

fn relabeled(bytes: &[u8], magic: &[u8; 4]) -> Vec<u8> {
    let mut copy = bytes.to_vec();
    copy[..4].copy_from_slice(magic);
    copy
}

#[test]
fn extended_encodings_keep_legacy_decoder_rules() {
    let config = PhysicsConfig::default();
    let id = BackendId::new("fixture", 1, 1);

    // Legacy states keep LNCS and LNPH version 1.
    let plain = legacy();
    assert!(!plain.is_extended());
    let plain_bytes = plain.encode().unwrap();
    assert_eq!(header(&plain_bytes), (&b"LNCS"[..], 1));
    assert_eq!(CommandState::decode(&plain_bytes).unwrap(), plain);
    let factory = FixedFactory::default();
    let fixed_id = factory.id().clone();
    let mut world = PhysicsWorld::new(Arc::new(factory), fixed_id, config.clone()).unwrap();
    world
        .step(&[
            body(1, BodyKind::Static),
            collider(
                1,
                1,
                ColliderShape::Convex(ConvexShape::Circle { radius: Fx::ONE }),
            ),
        ])
        .unwrap();
    assert_eq!(header(&world.snapshot()), (&b"LNPH"[..], 1));
    assert_eq!(
        header(&encode_checkpoint(&id, &config, 1, &plain_bytes).unwrap()),
        (&b"LNPH"[..], 1)
    );

    // Edges and chains round trip under LNCX and LNPX.
    let state = extended();
    assert!(state.is_extended());
    let bytes = state.encode().unwrap();
    assert_eq!(header(&bytes), (&b"LNCX"[..], 1));
    assert_eq!(EXTENDED_COMMAND_STATE_VERSION, 1);
    let decoded = CommandState::decode(&bytes).unwrap();
    assert_eq!(decoded, state);
    assert_eq!(decoded.encode().unwrap(), bytes);
    assert_eq!(
        hash_command_state(&bytes),
        hash_command_state(&decoded.encode().unwrap())
    );
    let envelope = encode_extended_checkpoint(&id, &config, state.tick(), &bytes).unwrap();
    assert_eq!(header(&envelope), (&b"LNPX"[..], 1));
    assert!(is_extended_checkpoint(&envelope));
    assert!(!is_extended_checkpoint(
        &encode_checkpoint(&id, &config, 1, &bytes).unwrap()
    ));
    let frame = decode_checkpoint(&id, &config, &envelope).unwrap();
    assert_eq!((frame.tick, frame.state), (state.tick(), &bytes[..]));
    assert_eq!(EXTENDED_CHECKPOINT_VERSION, 1);

    // The frozen decoder rules hold under both magics.
    for (good, decode) in [
        (
            plain_bytes.clone(),
            CommandState::decode as fn(&[u8]) -> Result<CommandState, PhysicsError>,
        ),
        (bytes.clone(), CommandState::decode),
    ] {
        for version in [0, 2] {
            assert_eq!(
                decode(&with_version(&good, version)).unwrap_err(),
                PhysicsError::IncompatibleCheckpoint
            );
        }
        assert_eq!(
            decode(&flipped(&good)).unwrap_err(),
            PhysicsError::InvalidCheckpoint
        );
    }
    for good in [
        encode_checkpoint(&id, &config, 1, &plain_bytes).unwrap(),
        envelope.clone(),
    ] {
        for version in [0, 2] {
            assert_eq!(
                decode_checkpoint(&id, &config, &with_version(&good, version)).unwrap_err(),
                PhysicsError::IncompatibleCheckpoint
            );
        }
        assert_eq!(
            decode_checkpoint(&id, &config, &flipped(&good)).unwrap_err(),
            PhysicsError::InvalidCheckpoint
        );
    }
    // Each state has one encoding: a legacy state under LNCX and an edge under LNCS are corrupt.
    assert_eq!(
        CommandState::decode(&relabeled(&plain_bytes, b"LNCX")).unwrap_err(),
        PhysicsError::InvalidCheckpoint
    );
    assert_eq!(
        CommandState::decode(&relabeled(&bytes, b"LNCS")).unwrap_err(),
        PhysicsError::InvalidCheckpoint
    );
    for len in 0..bytes.len() {
        assert!(CommandState::decode(&bytes[..len]).is_err());
    }

    // LNFX: segment features and parked flags round trip at the byte level.
    let row = |x: i32, parked: bool| BodyRow {
        pose: Pose {
            position: WorldPos::from_units(Fx::from_int(x), Fx::ZERO),
            rotation: Angle(0x1234_5678),
        },
        velocity: Velocity {
            linear: u(1, -2),
            angular: Fx(-3),
        },
        sleeping: parked,
        still: 9,
        parked,
    };
    let mut contacts = BTreeMap::new();
    contacts.insert(
        (ColliderId(1), ColliderId(3), Feature::Point(1)),
        [Fx(5), Fx(-6)],
    );
    contacts.insert(
        (
            ColliderId(1),
            ColliderId(3),
            Feature::Tile(TileCoord { x: -4, y: 7 }),
        ),
        [Fx(7), Fx(8)],
    );
    contacts.insert(
        (ColliderId(2), ColliderId(3), Feature::Segment(0)),
        [Fx(9), Fx(10)],
    );
    contacts.insert(
        (ColliderId(2), ColliderId(4), Feature::Segment(70_000)),
        [Fx(-11), Fx(12)],
    );
    let payload = SolverPayload {
        position_iterations: 3,
        topology: state.clone(),
        bodies: BTreeMap::from([(BodyId(1), row(1, false)), (BodyId(2), row(2, true))]),
        joints: BTreeMap::new(),
        contacts,
    };
    let lnfx = encode_lnfx(&payload).unwrap();
    assert_eq!(header(&lnfx), (&b"LNFX"[..], 1));
    assert_eq!(decode_lnfx(&lnfx).unwrap(), payload);
    assert_eq!(encode_lnfx(&decode_lnfx(&lnfx).unwrap()).unwrap(), lnfx);
    // The last row is the 70,000 segment of colliders 2 and 4: tag 2, its index, then two impulses.
    let tail = &lnfx[lnfx.len() - 29..];
    assert_eq!(
        &tail[..16],
        &[2, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0]
    );
    assert_eq!(tail[16], 2);
    assert_eq!(&tail[17..21], &70_000u32.to_le_bytes());
    // Flipping the second body's parked flag changes one byte and decodes to an unparked body.
    let mut unparked = payload.clone();
    unparked.bodies.get_mut(&BodyId(2)).unwrap().parked = false;
    let other = encode_lnfx(&unparked).unwrap();
    assert_eq!(other.len(), lnfx.len());
    assert_eq!(lnfx.iter().zip(&other).filter(|(a, b)| a != b).count(), 1);
    assert_eq!(decode_lnfx(&other).unwrap(), unparked);
    for version in [0, 2] {
        assert_eq!(
            decode_lnfx(&with_version(&lnfx, version)).unwrap_err(),
            PhysicsError::IncompatibleCheckpoint
        );
    }
    assert_eq!(
        decode_lnfx(&flipped(&lnfx)).unwrap_err(),
        PhysicsError::InvalidCheckpoint
    );
    for len in 0..lnfx.len() {
        assert!(decode_lnfx(&lnfx[..len]).is_err());
    }
    let mut trailing = lnfx.clone();
    trailing.push(0);
    assert_eq!(
        decode_lnfx(&trailing).unwrap_err(),
        PhysicsError::InvalidCheckpoint
    );
}
