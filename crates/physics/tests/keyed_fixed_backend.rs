//! Test 7, part b (shapes and maps contract, fixed rule 14 and 17): on the fixed backend, removing
//! a keyed convex or tile collider wakes the sleeping stack resting on it while an unkeyed removal
//! does not, a same-batch reinsert drops the collider's warm-start rows, and keyed states snapshot
//! and restore under `LNPX` and `LNFX`.

use physics::keyed::*;
use physics::solver_codec::{decode_lnfx, encode_lnfx};
use physics::*;
use std::sync::Arc;
use world::ChunkCoord;

fn half() -> Fx {
    Fx::ONE.div(Fx::from_int(2))
}

fn insert_body(id: BodyId, kind: BodyKind, at: Pose) -> PhysicsCommand {
    PhysicsCommand::InsertBody(
        id,
        BodyDef {
            kind,
            pose: at,
            velocity: Velocity::default(),
        },
    )
}

fn collider(owner: BodyId, shape: ColliderShape) -> ColliderDef {
    ColliderDef {
        body: owner,
        local_pose: LocalPose::default(),
        shape,
        filter: CollisionFilter::ALL,
        material: Material::default(),
        kind: ColliderKind::Solid,
    }
}

/// A floor slab, on a body half a unit down so its top is at y = 0.
fn slab() -> ColliderShape {
    ColliderShape::Convex(ConvexShape::Aabb {
        half_extents: Vec2Fx::new(Fx::from_int(8), half()),
    })
}

/// One row of solid tiles whose top is at y = 0.
fn tile_row() -> ColliderShape {
    ColliderShape::TileMap {
        bounds: TileRect {
            min: TileCoord { x: -4, y: -1 },
            size: [8, 1],
        },
        solid: (-4..4).map(|x| TileCoord { x, y: -1 }).collect(),
    }
}

fn backend() -> Box<dyn PhysicsBackend> {
    let factory = FixedFactory::default();
    let id = factory.id().clone();
    let mut registry = Registry::default();
    registry.register(id.clone(), &factory).unwrap();
    registry.create(&id, &PhysicsConfig::default()).unwrap()
}

/// A stack of three boxes on a floor on `owner`, placed so the floor's top is at y = 0.
fn scene(
    owner: BodyId,
    floor: ColliderId,
    shape: ColliderShape,
    can_sleep: bool,
) -> Vec<PhysicsCommand> {
    let at = match shape {
        ColliderShape::TileMap { .. } => Pose::default(),
        _ => Pose {
            position: WorldPos::from_units(Fx::ZERO, half().neg()),
            ..Pose::default()
        },
    };
    let mut commands = Vec::new();
    for id in 1..=3u64 {
        let kind = BodyKind::Dynamic {
            mass: Fx::ONE,
            inertia: Fx::ONE,
            ccd: false,
            can_sleep,
        };
        let at = Pose {
            position: WorldPos::from_units(Fx::ZERO, Fx::from_int(id as i32 - 1).add(half())),
            ..Pose::default()
        };
        commands.push(insert_body(BodyId(id), kind, at));
        let shape = ColliderShape::Convex(ConvexShape::Box {
            half_extents: Vec2Fx::new(half(), half()),
        });
        commands.push(PhysicsCommand::InsertCollider(
            ColliderId(id),
            collider(BodyId(id), shape),
        ));
    }
    // After the boxes, so an unkeyed floor with higher IDs passes the high-water rule.
    commands.push(insert_body(owner, BodyKind::Static, at));
    commands.push(PhysicsCommand::InsertCollider(
        floor,
        collider(owner, shape),
    ));
    commands
}

fn run(commands: Vec<PhysicsCommand>, ticks: u32) -> Box<dyn PhysicsBackend> {
    let mut world = backend();
    world.step(&commands).unwrap();
    for _ in 1..ticks {
        world.step(&[]).unwrap();
    }
    world
}

fn asleep(world: &dyn PhysicsBackend) -> [bool; 3] {
    [1, 2, 3].map(|id| world.body(BodyId(id)).unwrap().sleeping)
}

fn round_trips(world: &dyn PhysicsBackend) {
    let bytes = world.snapshot();
    assert_eq!(&bytes[..4], b"LNPX");
    let mut restored = backend();
    restored.restore(&bytes).unwrap();
    assert_eq!(restored.snapshot(), bytes);
    assert_eq!(restored.state_hash(), world.state_hash());
}

#[test]
fn keyed_ids_wake_and_round_trip_on_the_fixed_backend() {
    let tiles = chunk_tiles(0, ChunkCoord { x: -1, y: -1 }).unwrap();
    let slab_key = shape_collider(1, world::shapes::ShapeId(4), 0, 0).unwrap();
    for (owner, floor, shape) in [
        (STREAM_BODY, slab_key, slab()),
        (STREAM_BODY, tiles, tile_row()),
        (BodyId(KEYED | 9), slab_key, slab()),
    ] {
        let mut world = run(scene(owner, floor, shape, true), 400);
        assert_eq!(asleep(world.as_ref()), [true; 3], "{floor:?} never slept");
        round_trips(world.as_ref());
        world
            .step(&[PhysicsCommand::RemoveCollider(floor)])
            .unwrap();
        assert_eq!(
            asleep(world.as_ref()),
            [false; 3],
            "{floor:?} left the stack asleep"
        );
        let before = world.body(BodyId(1)).unwrap().pose.position;
        for _ in 0..10 {
            world.step(&[]).unwrap();
        }
        assert_ne!(world.body(BodyId(1)).unwrap().pose.position, before);
        round_trips(world.as_ref());
    }

    // An unkeyed floor keeps today's behavior: the stack sleeps on in the air.
    let mut plain = run(scene(BodyId(10), ColliderId(10), slab(), true), 400);
    assert_eq!(asleep(plain.as_ref()), [true; 3]);
    assert_eq!(&plain.snapshot()[..4], b"LNPH");
    plain
        .step(&[PhysicsCommand::RemoveCollider(ColliderId(10))])
        .unwrap();
    assert_eq!(asleep(plain.as_ref()), [true; 3]);

    // A same-batch reinsert is a new collider: it starts with no warm rows, exactly like the same
    // world restored with that collider's rows stripped.
    let awake = run(scene(STREAM_BODY, slab_key, slab(), false), 30);
    let def = collider(STREAM_BODY, slab());
    let mut reinserted = backend();
    reinserted.restore(&awake.snapshot()).unwrap();
    reinserted
        .step(&[
            PhysicsCommand::RemoveCollider(slab_key),
            PhysicsCommand::InsertCollider(slab_key, def),
        ])
        .unwrap();
    let factory = FixedFactory::default();
    let config = PhysicsConfig::default();
    let bytes = awake.snapshot();
    let frame = decode_checkpoint(factory.id(), &config, &bytes).unwrap();
    let mut payload = decode_lnfx(frame.state).unwrap();
    let rows = payload.contacts.len();
    payload
        .contacts
        .retain(|(first, second, _), _| *first != slab_key && *second != slab_key);
    assert!(payload.contacts.len() < rows, "the slab had no warm rows");
    let state = encode_lnfx(&payload).unwrap();
    let stripped = encode_extended_checkpoint(factory.id(), &config, frame.tick, &state).unwrap();
    let mut cold = backend();
    cold.restore(&stripped).unwrap();
    cold.step(&[]).unwrap();
    let mut warm = backend();
    warm.restore(&bytes).unwrap();
    warm.step(&[]).unwrap();
    for id in 1..=3 {
        let body = reinserted.body(BodyId(id)).unwrap();
        assert_eq!(body, cold.body(BodyId(id)).unwrap());
    }
    assert!((1..=3).any(|id| warm.body(BodyId(id)) != reinserted.body(BodyId(id))));

    // `PhysicsWorld::clone` restores through the same path.
    let mut game = PhysicsWorld::new(
        Arc::new(FixedFactory::default()),
        fixed_backend_id(),
        PhysicsConfig::default(),
    )
    .unwrap();
    game.step(&scene(STREAM_BODY, tiles, tile_row(), true))
        .unwrap();
    game.step(&[]).unwrap();
    assert_eq!(game.clone().snapshot(), game.snapshot());
}
