//! Decode, version and corruption tests for the shared command-topology codec.

use fixed::{Fx, Vec2Fx, WorldPos};
use physics::*;

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn pose(x: i32, y: i32) -> Pose {
    Pose {
        position: WorldPos::from_units(Fx::from_int(x), Fx::from_int(y)),
        rotation: Angle(0),
    }
}

fn insert_body(id: u64, kind: BodyKind, at: Pose, velocity: Velocity) -> PhysicsCommand {
    PhysicsCommand::InsertBody(
        BodyId(id),
        BodyDef {
            kind,
            pose: at,
            velocity,
        },
    )
}

fn insert_collider(
    id: u64,
    body: u64,
    local_pose: LocalPose,
    shape: ColliderShape,
    kind: ColliderKind,
) -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        ColliderId(id),
        ColliderDef {
            body: BodyId(body),
            local_pose,
            shape,
            filter: CollisionFilter::ALL,
            material: Material::default(),
            kind,
        },
    )
}

fn static_body(id: u64, at: Pose) -> PhysicsCommand {
    insert_body(id, BodyKind::Static, at, Velocity::default())
}

fn representative_state() -> CommandState {
    let dynamic = BodyKind::Dynamic {
        mass: Fx::ONE,
        inertia: Fx::from_int(2),
        ccd: true,
        can_sleep: false,
    };
    let commands = vec![
        insert_body(
            1,
            dynamic,
            Pose {
                position: WorldPos::from_units(Fx::from_int(10), Fx::from_int(-3)),
                rotation: Angle(1 << 30),
            },
            Velocity {
                linear: v(1, 0),
                angular: Fx(32_768),
            },
        ),
        insert_body(2, BodyKind::Kinematic, pose(-5, 7), Velocity::default()),
        static_body(3, Pose::default()),
        insert_collider(
            1,
            1,
            LocalPose {
                offset: v(1, 2),
                rotation: Angle(1_234),
            },
            ColliderShape::Convex(ConvexShape::Circle {
                radius: Fx::from_int(2),
            }),
            ColliderKind::Solid,
        ),
        insert_collider(
            2,
            3,
            LocalPose::default(),
            ColliderShape::Convex(ConvexShape::Aabb {
                half_extents: v(1, 2),
            }),
            ColliderKind::Sensor,
        ),
        insert_collider(
            3,
            2,
            LocalPose {
                offset: v(0, 1),
                rotation: Angle(7),
            },
            ColliderShape::Convex(ConvexShape::Box {
                half_extents: v(3, 4),
            }),
            ColliderKind::OneWay {
                local_normal: Vec2Fx::new(Fx::ZERO, Fx::ONE),
            },
        ),
        insert_collider(
            4,
            1,
            LocalPose::default(),
            ColliderShape::Convex(ConvexShape::Polygon {
                vertices: vec![v(0, 0), v(4, 0), v(4, 4), v(0, 4)],
            }),
            ColliderKind::Solid,
        ),
        insert_collider(
            5,
            1,
            LocalPose::default(),
            ColliderShape::Convex(ConvexShape::Capsule {
                half_segment: Fx::ONE,
                radius: Fx::from_int(1),
            }),
            ColliderKind::Solid,
        ),
        insert_collider(
            6,
            3,
            LocalPose::default(),
            ColliderShape::TileMap {
                bounds: TileRect {
                    min: TileCoord { x: -2, y: -1 },
                    size: [3, 2],
                },
                solid: vec![
                    TileCoord { x: -2, y: -1 },
                    TileCoord { x: -1, y: -1 },
                    TileCoord { x: -1, y: 0 },
                ],
            },
            ColliderKind::Solid,
        ),
    ];
    CommandState::default()
        .stage(&PhysicsConfig::default(), &commands)
        .unwrap()
        .state
}

#[test]
fn command_state_round_trips_through_its_canonical_bytes() {
    let state = representative_state();
    let bytes = state.encode().unwrap();
    let decoded = decode_command_state(&bytes).unwrap();
    assert_eq!(decoded, state);
    assert_eq!(decoded.encode().unwrap(), bytes);
    assert_eq!(decoded.tick(), 1);
    assert_eq!(decoded.high_water(), [3, 6, 0]);
    for id in [1, 2, 3] {
        assert_eq!(decoded.body(BodyId(id)), state.body(BodyId(id)));
    }
    for id in 1..=6 {
        assert_eq!(
            decoded.collider(ColliderId(id)),
            state.collider(ColliderId(id))
        );
    }
    assert_eq!(CommandState::decode(&bytes).unwrap(), state);
    assert_eq!(
        CommandState::default(),
        decode_command_state(&CommandState::default().encode().unwrap()).unwrap()
    );
    let config = PhysicsConfig::default();
    let next = decoded
        .stage(&config, &[static_body(4, pose(2, 2))])
        .unwrap()
        .state;
    assert_eq!(next.tick(), 2);
    assert_eq!(next.high_water(), [4, 6, 0]);
    assert!(next.stage(&config, &[static_body(3, pose(0, 0))]).is_err());
}

#[test]
fn decode_rejects_versions_and_corrupt_bytes() {
    let state = representative_state();
    let bytes = state.encode().unwrap();
    let mut wrong = bytes.clone();
    wrong[4..8].copy_from_slice(&(COMMAND_STATE_VERSION + 1).to_le_bytes());
    assert_eq!(
        decode_command_state(&wrong).unwrap_err(),
        PhysicsError::IncompatibleCheckpoint
    );
    let mut zero = bytes.clone();
    zero[4..8].copy_from_slice(&0u32.to_le_bytes());
    assert_eq!(
        decode_command_state(&zero).unwrap_err(),
        PhysicsError::IncompatibleCheckpoint
    );
    let mut magic = bytes.clone();
    magic[0] ^= 1;
    assert_eq!(
        decode_command_state(&magic).unwrap_err(),
        PhysicsError::InvalidCheckpoint
    );
    for len in 0..bytes.len() {
        assert_eq!(
            decode_command_state(&bytes[..len]).unwrap_err(),
            PhysicsError::InvalidCheckpoint,
            "prefix of {len} bytes"
        );
    }
    let mut appended = bytes.clone();
    appended.push(0);
    assert_eq!(
        decode_command_state(&appended).unwrap_err(),
        PhysicsError::InvalidCheckpoint
    );
    let mut trailing = bytes.clone();
    trailing.extend([0; 8]);
    assert_eq!(
        decode_command_state(&trailing).unwrap_err(),
        PhysicsError::InvalidCheckpoint
    );
}

#[test]
fn decode_rejects_inconsistent_ids_tags_and_counts() {
    let state = CommandState::default()
        .stage(
            &PhysicsConfig::default(),
            &[static_body(1, pose(0, 0)), static_body(2, pose(1, 0))],
        )
        .unwrap()
        .state;
    let bytes = state.encode().unwrap();
    // Header: magic, version, tick, three high-water marks, body count.
    const FIRST_ID: usize = 44;
    const FIRST_KIND: usize = 52;
    const FIRST_RECORD: usize = 41;
    let mut zero_id = bytes.clone();
    zero_id[FIRST_ID..FIRST_ID + 8].copy_from_slice(&0u64.to_le_bytes());
    assert_eq!(
        decode_command_state(&zero_id).unwrap_err(),
        PhysicsError::InvalidCheckpoint
    );
    let mut above = bytes.clone();
    above[FIRST_ID..FIRST_ID + 8].copy_from_slice(&9u64.to_le_bytes());
    assert_eq!(
        decode_command_state(&above).unwrap_err(),
        PhysicsError::InvalidCheckpoint
    );
    let mut descending = bytes.clone();
    let second = FIRST_ID + FIRST_RECORD;
    descending[second..second + 8].copy_from_slice(&1u64.to_le_bytes());
    assert_eq!(
        decode_command_state(&descending).unwrap_err(),
        PhysicsError::InvalidCheckpoint
    );
    let mut tag = bytes.clone();
    tag[FIRST_KIND] = 9;
    assert_eq!(
        decode_command_state(&tag).unwrap_err(),
        PhysicsError::InvalidCheckpoint
    );
    let mut huge = bytes.clone();
    huge[40..44].copy_from_slice(&u32::MAX.to_le_bytes());
    assert_eq!(
        decode_command_state(&huge).unwrap_err(),
        PhysicsError::InvalidCheckpoint
    );
    // A dynamic body carries two boolean bytes after mass and inertia.
    let dynamic = CommandState::default()
        .stage(
            &PhysicsConfig::default(),
            &[insert_body(
                1,
                BodyKind::Dynamic {
                    mass: Fx::ONE,
                    inertia: Fx::ONE,
                    ccd: true,
                    can_sleep: true,
                },
                pose(0, 0),
                Velocity::default(),
            )],
        )
        .unwrap()
        .state;
    let mut flags = dynamic.encode().unwrap();
    assert_eq!(flags[FIRST_KIND], 0);
    flags[FIRST_KIND + 9] = 2;
    assert_eq!(
        decode_command_state(&flags).unwrap_err(),
        PhysicsError::InvalidCheckpoint
    );
}
