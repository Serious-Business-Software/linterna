//! Scripted restore parity through the shared command-topology codec.

use fixed::{Fx, Vec2Fx, WorldPos};
use physics::scripted::{Frame, ScriptedFactory, Transition};
use physics::*;

fn pose(x: i32, y: i32) -> Pose {
    Pose {
        position: WorldPos::from_units(Fx::from_int(x), Fx::from_int(y)),
        rotation: Angle(0),
    }
}

fn insert_body(id: u64, kind: BodyKind, at: Pose) -> PhysicsCommand {
    PhysicsCommand::InsertBody(
        BodyId(id),
        BodyDef {
            kind,
            pose: at,
            velocity: Velocity::default(),
        },
    )
}

fn view(at: Pose) -> BodyState {
    BodyState {
        pose: at,
        velocity: Velocity::default(),
        sleeping: false,
    }
}

fn circle(body: u64) -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        ColliderId(2),
        ColliderDef {
            body: BodyId(body),
            local_pose: LocalPose::default(),
            shape: ColliderShape::Convex(ConvexShape::Circle { radius: Fx::ONE }),
            filter: CollisionFilter::ALL,
            material: Material::default(),
            kind: ColliderKind::Solid,
        },
    )
}

fn tiles() -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        ColliderId(1),
        ColliderDef {
            body: BodyId(1),
            local_pose: LocalPose::default(),
            shape: ColliderShape::TileMap {
                bounds: TileRect {
                    min: TileCoord { x: -1, y: -1 },
                    size: [2, 2],
                },
                solid: vec![],
            },
            filter: CollisionFilter::ALL,
            material: Material::default(),
            kind: ColliderKind::Solid,
        },
    )
}

fn setup() -> Vec<PhysicsCommand> {
    vec![
        insert_body(1, BodyKind::Static, pose(0, 0)),
        insert_body(2, BodyKind::Kinematic, pose(3, 0)),
        tiles(),
        circle(2),
    ]
}

fn edits() -> Vec<PhysicsCommand> {
    vec![
        PhysicsCommand::EditTiles(
            ColliderId(1),
            vec![
                TileEdit {
                    at: TileCoord { x: -1, y: -1 },
                    solid: true,
                },
                TileEdit {
                    at: TileCoord { x: 0, y: 0 },
                    solid: true,
                },
            ],
        ),
        PhysicsCommand::SetFilter(
            ColliderId(2),
            CollisionFilter {
                layers: 0x10,
                mask: 0x20,
            },
        ),
        PhysicsCommand::RemoveBody(BodyId(2)),
    ]
}

fn world() -> (ScriptedFactory, PhysicsConfig) {
    let id = BackendId::new("topology-restore", 1, 1);
    let frames = vec![
        Frame {
            transitions: vec![Transition {
                commands: setup(),
                next: 1,
            }],
            ..Frame::default()
        },
        Frame {
            bodies: vec![(BodyId(2), view(pose(4, 0)))],
            transitions: vec![Transition {
                commands: edits(),
                next: 2,
            }],
            ..Frame::default()
        },
        Frame {
            transitions: vec![Transition {
                commands: vec![],
                next: 3,
            }],
            ..Frame::default()
        },
        Frame::default(),
    ];
    let config = PhysicsConfig {
        gravity: Vec2Fx::ZERO,
        ..PhysicsConfig::default()
    };
    (ScriptedFactory::new(id, frames).unwrap(), config)
}

#[test]
fn scripted_restore_rebuilds_the_same_canonical_topology() {
    let (factory, config) = world();
    let id = BackendId::new("topology-restore", 1, 1);
    let mut original = factory.create(&id, &config).unwrap();
    original.step(&setup()).unwrap();
    let checkpoint = original.snapshot();
    let hash = original.state_hash();
    let bytes = original.topology().unwrap().encode().unwrap();
    let mut restored = factory.create(&id, &config).unwrap();
    restored.restore(&checkpoint).unwrap();
    assert_eq!(restored.snapshot(), checkpoint);
    assert_eq!(restored.state_hash(), hash);
    assert_eq!(restored.topology(), original.topology());
    assert_eq!(restored.topology().unwrap().encode().unwrap(), bytes);
    assert_eq!(restored.topology().unwrap().tick(), 1);
    assert_eq!(restored.topology().unwrap().high_water(), [2, 2, 0]);
    assert_eq!(restored.body(BodyId(2)), original.body(BodyId(2)));
    assert_eq!(restored.body(BodyId(2)), Some(view(pose(4, 0))));
    // High-water marks survive restoration, so a reinserted body ID is stale.
    assert!(
        restored
            .step(&[insert_body(2, BodyKind::Kinematic, pose(5, 0))])
            .is_err()
    );
    assert_eq!(restored.snapshot(), checkpoint);
    assert_eq!(restored.topology().unwrap().high_water(), [2, 2, 0]);
    // The continuation stays equal after a topology edit.
    assert_eq!(
        original.step(&edits()).unwrap(),
        restored.step(&edits()).unwrap()
    );
    assert_eq!(original.snapshot(), restored.snapshot());
    let edited = original.topology().unwrap();
    assert_eq!(edited.tick(), 2);
    assert_eq!(edited.high_water(), [2, 2, 0]);
    assert!(edited.body(BodyId(2)).is_none());
    assert!(edited.collider(ColliderId(2)).is_none());
    let edited_bytes = edited.encode().unwrap();
    let edited_checkpoint = original.snapshot();
    let mut again = factory.create(&id, &config).unwrap();
    again.restore(&edited_checkpoint).unwrap();
    assert_eq!(again.topology(), Some(edited));
    assert_eq!(again.topology().unwrap().encode().unwrap(), edited_bytes);
    assert_eq!(again.snapshot(), original.snapshot());
}
