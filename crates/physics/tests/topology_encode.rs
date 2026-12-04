//! Canonical encoding tests for the shared command-topology codec.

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

fn bodies() -> Vec<PhysicsCommand> {
    vec![
        insert_body(
            1,
            BodyKind::Dynamic {
                mass: Fx::ONE,
                inertia: Fx::from_int(2),
                ccd: true,
                can_sleep: false,
            },
            Pose {
                position: WorldPos::from_units(Fx::from_int(10), Fx::from_int(-3)),
                rotation: Angle(1 << 30),
            },
            Velocity {
                linear: v(1, 0),
                angular: Fx(32_768),
            },
        ),
        insert_body(
            2,
            BodyKind::Kinematic,
            Pose {
                position: WorldPos::from_units(Fx::from_int(-5), Fx::from_int(7)),
                rotation: Angle(u32::MAX),
            },
            Velocity::default(),
        ),
        insert_body(3, BodyKind::Static, Pose::default(), Velocity::default()),
    ]
}

fn colliders() -> Vec<PhysicsCommand> {
    let attached = |offset: Vec2Fx, rotation: Angle| LocalPose { offset, rotation };
    vec![
        insert_collider(
            1,
            1,
            attached(v(1, 2), Angle(1_234)),
            ColliderShape::Convex(ConvexShape::Circle {
                radius: Fx::from_int(2),
            }),
            ColliderKind::Solid,
        ),
        insert_collider(
            2,
            3,
            attached(v(1, 0), Angle(0)),
            ColliderShape::Convex(ConvexShape::Aabb {
                half_extents: v(1, 2),
            }),
            ColliderKind::Sensor,
        ),
        insert_collider(
            3,
            2,
            attached(v(0, 1), Angle(7)),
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
            attached(v(0, 0), Angle(0)),
            ColliderShape::Convex(ConvexShape::Polygon {
                vertices: vec![v(0, 0), v(4, 0), v(4, 4), v(0, 4)],
            }),
            ColliderKind::Solid,
        ),
        insert_collider(
            5,
            1,
            attached(v(0, 0), Angle(0)),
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
    ]
}

fn joints() -> Vec<PhysicsCommand> {
    vec![
        PhysicsCommand::InsertJoint(
            JointId(1),
            JointDef {
                bodies: [BodyId(1), BodyId(2)],
                anchors: [v(0, 0), v(1, 1)],
                collide_connected: true,
                kind: JointKind::Distance {
                    length: Fx::from_int(2),
                },
            },
        ),
        PhysicsCommand::InsertJoint(
            JointId(2),
            JointDef {
                bodies: [BodyId(1), BodyId(3)],
                anchors: [v(0, 1), v(1, 0)],
                collide_connected: false,
                kind: JointKind::Revolute,
            },
        ),
        PhysicsCommand::InsertJoint(
            JointId(3),
            JointDef {
                bodies: [BodyId(2), BodyId(3)],
                anchors: [v(1, 0), v(0, 1)],
                collide_connected: true,
                kind: JointKind::Prismatic {
                    local_axis_a: Vec2Fx::new(Fx::ZERO, Fx::ONE),
                    reference_angle: Angle(9),
                    travel: Some([Fx::ONE.neg(), Fx::ONE]),
                },
            },
        ),
        PhysicsCommand::InsertJoint(
            JointId(4),
            JointDef {
                bodies: [BodyId(1), BodyId(2)],
                anchors: [v(0, 0), v(0, 0)],
                collide_connected: false,
                kind: JointKind::Weld {
                    reference_angle: Angle(1 << 31),
                },
            },
        ),
    ]
}

/// The same topology reached by interleaving the independent insert families differently.
fn interleaved(alternate: bool) -> Vec<PhysicsCommand> {
    let mut commands = bodies();
    let colliders = colliders();
    let joints = joints();
    if alternate {
        commands.extend(colliders[..2].iter().cloned());
        commands.push(joints[0].clone());
        commands.extend(colliders[2..4].iter().cloned());
        commands.extend(joints[1..3].iter().cloned());
        commands.extend(colliders[4..].iter().cloned());
        commands.push(joints[3].clone());
    } else {
        commands.extend(colliders);
        commands.extend(joints);
    }
    commands
}

#[test]
fn equal_command_states_encode_to_identical_canonical_bytes() {
    let config = PhysicsConfig::default();
    let left = CommandState::default()
        .stage(&config, &interleaved(false))
        .unwrap()
        .state;
    let right = CommandState::default()
        .stage(&config, &interleaved(true))
        .unwrap()
        .state;
    assert_eq!(left.tick(), 1);
    assert_eq!(right.tick(), 1);
    assert_eq!(left.high_water(), [3, 6, 4]);
    assert_eq!(left.high_water(), right.high_water());
    let bytes = encode_command_state(&left).unwrap();
    assert_eq!(bytes, left.encode().unwrap());
    assert_eq!(bytes, encode_command_state(&right).unwrap());
    assert_eq!(bytes, right.encode().unwrap());
    assert_eq!(bytes, encode_command_state(&left).unwrap());
    assert_eq!(&bytes[..4], b"LNCS");
    assert_eq!(
        u32::from_le_bytes(bytes[4..8].try_into().unwrap()),
        COMMAND_STATE_VERSION
    );
    assert_eq!(hash_command_state(&bytes), hash_checkpoint(&bytes));
}

#[test]
fn topology_bytes_cover_high_water_marks_tick_and_contained_state() {
    let config = PhysicsConfig::default();
    let first = insert_body(1, BodyKind::Static, Pose::default(), Velocity::default());
    let second = insert_body(2, BodyKind::Static, pose(1, 1), Velocity::default());
    let kept = CommandState::default()
        .stage(
            &config,
            &[first.clone(), second, PhysicsCommand::RemoveBody(BodyId(2))],
        )
        .unwrap()
        .state;
    let plain = CommandState::default()
        .stage(&config, &[first])
        .unwrap()
        .state;
    assert_eq!(kept.tick(), plain.tick());
    assert_eq!(kept.high_water(), [2, 0, 0]);
    assert_eq!(plain.high_water(), [1, 0, 0]);
    let kept_bytes = encode_command_state(&kept).unwrap();
    let plain_bytes = plain.encode().unwrap();
    assert_ne!(kept_bytes, plain_bytes);
    let later = plain.stage(&config, &[]).unwrap().state;
    assert_eq!(later.tick(), 2);
    let later_bytes = later.encode().unwrap();
    assert_ne!(plain_bytes, later_bytes);
    assert_eq!(later_bytes, encode_command_state(&later).unwrap());
    for bytes in [&kept_bytes, &plain_bytes, &later_bytes] {
        assert_eq!(hash_command_state(bytes), hash_checkpoint(bytes));
    }
    assert_ne!(
        hash_command_state(&plain_bytes),
        hash_command_state(&later_bytes)
    );
}
