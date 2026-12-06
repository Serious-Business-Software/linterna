//! A game owns a physics world through the backend trait: it sends one ordered batch per tick and keeps
//! the world's checkpoint in its state, so hashing, saving, cloning, restoring and replay all agree.

use physics::scripted::{Frame, ScriptedFactory, Transition};
use physics::*;
use std::sync::Arc;

fn identity() -> BackendId {
    BackendId::new("scripted-wiring", 1, 1)
}

fn setup() -> Vec<PhysicsCommand> {
    vec![
        PhysicsCommand::InsertBody(
            BodyId(1),
            BodyDef {
                kind: BodyKind::Static,
                pose: Pose {
                    position: WorldPos::from_units(Fx::from_int(0), Fx::from_int(0)),
                    ..Pose::default()
                },
                velocity: Velocity::default(),
            },
        ),
        PhysicsCommand::InsertCollider(
            ColliderId(1),
            ColliderDef {
                body: BodyId(1),
                local_pose: LocalPose::default(),
                shape: ColliderShape::Convex(ConvexShape::Aabb {
                    half_extents: Vec2Fx::new(Fx::from_int(8), Fx(32_768)),
                }),
                filter: CollisionFilter::ALL,
                material: Material::default(),
                kind: ColliderKind::Solid,
            },
        ),
        PhysicsCommand::InsertBody(
            BodyId(2),
            BodyDef {
                kind: BodyKind::Dynamic {
                    mass: Fx::ONE,
                    inertia: Fx::ONE,
                    ccd: false,
                    can_sleep: true,
                },
                pose: Pose {
                    position: WorldPos::from_units(Fx::from_int(0), Fx::from_int(2)),
                    ..Pose::default()
                },
                velocity: Velocity {
                    linear: Vec2Fx::new(Fx::ZERO, Fx::ZERO),
                    angular: Fx::ZERO,
                },
            },
        ),
        PhysicsCommand::InsertCollider(
            ColliderId(2),
            ColliderDef {
                body: BodyId(2),
                local_pose: LocalPose::default(),
                shape: ColliderShape::Convex(ConvexShape::Box {
                    half_extents: Vec2Fx::new(Fx(32_768), Fx(32_768)),
                }),
                filter: CollisionFilter::ALL,
                material: Material::default(),
                kind: ColliderKind::Solid,
            },
        ),
    ]
}

fn factory() -> Arc<ScriptedFactory> {
    let frames = vec![
        Frame {
            transitions: vec![Transition {
                commands: setup(),
                next: 1,
            }],
            ..Frame::default()
        },
        Frame {
            transitions: vec![Transition {
                commands: vec![],
                next: 2,
            }],
            ..Frame::default()
        },
        Frame {
            transitions: vec![Transition {
                commands: vec![],
                next: 2,
            }],
            ..Frame::default()
        },
    ];
    Arc::new(ScriptedFactory::new(identity(), frames).unwrap())
}

fn world() -> PhysicsWorld {
    let mut world = PhysicsWorld::new(factory(), identity(), PhysicsConfig::default()).unwrap();
    world.step(&setup()).unwrap();
    world.step(&[]).unwrap();
    world
}

fn hashed(world: &PhysicsWorld) -> StateHash {
    let mut hasher = game::StateHasher::new();
    world.hash_into(&mut hasher);
    hasher.finish()
}

#[test]
fn checkpoint_round_trip_restores_the_same_continuation() {
    let mut original = world();
    let checkpoint = original.checkpoint();
    assert_eq!(checkpoint.id, identity());
    let mut restored = PhysicsWorld::from_checkpoint(factory(), &checkpoint).unwrap();
    assert_eq!(restored.tick(), original.tick());
    assert_eq!(restored.state_hash(), original.state_hash());
    for _ in 0..3 {
        assert_eq!(restored.step(&[]).unwrap(), original.step(&[]).unwrap());
    }
    assert_eq!(restored.snapshot(), original.snapshot());
    assert_eq!(restored.body(BodyId(2)), original.body(BodyId(2)));
}

#[test]
fn a_clone_follows_the_original_tick_by_tick() {
    let mut original = world();
    let mut copy = original.clone();
    for _ in 0..3 {
        assert_eq!(copy.step(&[]).unwrap(), original.step(&[]).unwrap());
        assert_eq!(copy.state_hash(), original.state_hash());
    }
}

#[test]
fn the_state_hash_folds_in_the_checkpoint_bytes() {
    let a = world();
    let b = world();
    assert_eq!(hashed(&a), hashed(&b));
    assert_eq!(a.state_hash(), hash_checkpoint(&a.snapshot()));
    let mut later = a.clone();
    later.step(&[]).unwrap();
    assert_ne!(hashed(&later), hashed(&a));
}

#[test]
fn a_checkpoint_saves_and_loads_through_serde() {
    let checkpoint = world().checkpoint();
    let json = serde_json::to_string(&checkpoint).unwrap();
    let loaded: PhysicsCheckpoint = serde_json::from_str(&json).unwrap();
    assert_eq!(loaded, checkpoint);
    let restored = PhysicsWorld::from_checkpoint(factory(), &loaded).unwrap();
    assert_eq!(restored.snapshot(), checkpoint.bytes);
}

#[test]
fn restoring_another_identity_or_bad_bytes_changes_nothing() {
    let mut world = world();
    let before = world.state_hash();
    let mut foreign = world.checkpoint();
    foreign.id = BackendId::new("scripted-elsewhere", 1, 1);
    assert_eq!(
        world.restore(&foreign),
        Err(PhysicsError::IncompatibleCheckpoint)
    );
    let mut damaged = world.checkpoint();
    damaged.bytes.pop();
    assert!(world.restore(&damaged).is_err());
    assert_eq!(world.state_hash(), before);
}
