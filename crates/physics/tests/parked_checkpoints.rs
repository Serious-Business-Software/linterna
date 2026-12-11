//! Test 39 (shapes and maps contract, fixed rules 12 and 17): a fixed world snapshotted mid-park
//! restores into a fresh world, through the backend and through `PhysicsWorld::clone`, and
//! continues identically through the unpark; `LNFX` parked flags that disagree with the topology
//! are refused.

use physics::solver_codec::{decode_lnfx, encode_lnfx};
use physics::*;
use std::sync::Arc;

fn u(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn at(x: i32, y: i32) -> Pose {
    Pose {
        position: WorldPos::from_units(Fx::from_int(x), Fx::from_int(y)),
        ..Pose::default()
    }
}

fn body(id: u64, kind: BodyKind, pose: Pose, linear: Vec2Fx) -> PhysicsCommand {
    let velocity = Velocity {
        linear,
        angular: Fx::ONE.div(Fx::from_int(3)),
    };
    let velocity = match kind {
        BodyKind::Static => Velocity::default(),
        _ => velocity,
    };
    PhysicsCommand::InsertBody(
        BodyId(id),
        BodyDef {
            kind,
            pose,
            velocity,
        },
    )
}

fn solid(id: u64, owner: u64, half: Fx) -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        ColliderId(id),
        ColliderDef {
            body: BodyId(owner),
            local_pose: LocalPose::default(),
            shape: ColliderShape::Convex(ConvexShape::Box {
                half_extents: Vec2Fx::new(half, half),
            }),
            filter: CollisionFilter::ALL,
            material: Material::default(),
            kind: ColliderKind::Solid,
        },
    )
}

/// A hinged door (2) on a static post (1), a box (4) tumbling onto a floor (3) and a free box (5).
fn scene() -> Vec<PhysicsCommand> {
    let dynamic = BodyKind::Dynamic {
        mass: Fx::ONE,
        inertia: Fx::ONE,
        ccd: false,
        can_sleep: true,
    };
    vec![
        body(1, BodyKind::Static, at(0, 10), Vec2Fx::ZERO),
        body(2, dynamic, at(2, 10), u(0, 2)),
        body(3, BodyKind::Static, at(0, -21), Vec2Fx::ZERO),
        body(4, dynamic, at(-5, 1), u(2, 0)),
        body(5, dynamic, at(8, 4), u(-1, 1)),
        solid(2, 2, Fx::ONE.div(Fx::from_int(2))),
        solid(3, 3, Fx::from_int(20)),
        solid(4, 4, Fx::ONE),
        solid(5, 5, Fx::ONE.div(Fx::from_int(2))),
        PhysicsCommand::InsertJoint(
            JointId(1),
            JointDef {
                bodies: [BodyId(1), BodyId(2)],
                anchors: [Vec2Fx::ZERO, u(-2, 0)],
                collide_connected: false,
                kind: JointKind::Revolute,
            },
        ),
    ]
}

fn backend() -> Box<dyn PhysicsBackend> {
    let factory = FixedFactory::default();
    let id = factory.id().clone();
    let mut registry = Registry::default();
    registry.register(id.clone(), &factory).unwrap();
    registry.create(&id, &PhysicsConfig::default()).unwrap()
}

fn states(world: &dyn PhysicsBackend) -> Vec<(Option<BodyState>, bool)> {
    (1..=5)
        .map(|id| (world.body(BodyId(id)), world.is_parked(BodyId(id))))
        .collect()
}

/// The script both runs follow from tick `from` on: park the door and the tumbling box at tick
/// 30, unpark them at tick 150, and keep stepping to tick 220.
fn batch(tick: u32) -> Vec<PhysicsCommand> {
    let both = [BodyId(2), BodyId(4)];
    match tick {
        30 => both.map(PhysicsCommand::Park).to_vec(),
        150 => both.map(PhysicsCommand::Unpark).to_vec(),
        _ => Vec::new(),
    }
}

#[test]
fn parked_checkpoints_restore() {
    let mut original = backend();
    original.step(&scene()).unwrap();
    for tick in 2..=90 {
        original.step(&batch(tick)).unwrap();
    }
    assert!(original.is_parked(BodyId(2)) && original.is_parked(BodyId(4)));
    let bytes = original.snapshot();
    assert_eq!(&bytes[..4], b"LNPX");

    let mut restored = backend();
    restored.restore(&bytes).unwrap();
    assert_eq!(restored.snapshot(), bytes);
    assert_eq!(restored.state_hash(), original.state_hash());
    assert_eq!(states(restored.as_ref()), states(original.as_ref()));
    assert_eq!(restored.warm_row_counts(), original.warm_row_counts());
    for tick in 91..=220 {
        original.step(&batch(tick)).unwrap();
        restored.step(&batch(tick)).unwrap();
        assert_eq!(restored.snapshot(), original.snapshot(), "tick {tick}");
        assert_eq!(states(restored.as_ref()), states(original.as_ref()));
    }
    assert!(!restored.is_parked(BodyId(2)));
    assert_eq!(&restored.snapshot()[..4], b"LNPH");

    // A game state clone mid-park continues exactly like the world it came from.
    let mut game = PhysicsWorld::new(
        Arc::new(FixedFactory::default()),
        fixed_backend_id(),
        PhysicsConfig::default(),
    )
    .unwrap();
    game.step(&scene()).unwrap();
    for tick in 2..=60 {
        game.step(&batch(tick)).unwrap();
    }
    let mut copy = game.clone();
    assert_eq!(copy.snapshot(), game.snapshot());
    for tick in 61..=200 {
        game.step(&batch(tick)).unwrap();
        copy.step(&batch(tick)).unwrap();
        assert_eq!(copy.state_hash(), game.state_hash(), "tick {tick}");
    }

    // Parked flags must agree with the topology's parked set, both ways.
    let factory = FixedFactory::default();
    let config = PhysicsConfig::default();
    let frame = decode_checkpoint(factory.id(), &config, &bytes).unwrap();
    for (id, parked) in [(BodyId(2), false), (BodyId(5), true)] {
        let mut payload = decode_lnfx(frame.state).unwrap();
        payload.bodies.get_mut(&id).unwrap().parked = parked;
        let state = encode_lnfx(&payload).unwrap();
        let bad = encode_extended_checkpoint(factory.id(), &config, frame.tick, &state).unwrap();
        let mut target = backend();
        assert_eq!(target.restore(&bad), Err(PhysicsError::InvalidCheckpoint));
        assert_eq!(target.snapshot(), backend().snapshot());
    }
}
