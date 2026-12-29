//! Test 38 (shapes and maps contract, fixed rule 12): on the fixed backend a parked group keeps its
//! exact state and resumes as if no time had passed, parked bodies take no part in contacts, sensors
//! or debug drawing, parked states snapshot under `LNPX` with `LNFX` parked flags, and parked bodies
//! sleep on through the keyed collider-removal wake and the `EditTiles` global wake.

use physics::keyed::*;
use physics::solver_codec::decode_lnfx;
use physics::*;

fn half() -> Fx {
    Fx::ONE.div(Fx::from_int(2))
}

fn u(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn at(x: i32, y: i32) -> Pose {
    Pose {
        position: WorldPos::from_units(Fx::from_int(x), Fx::from_int(y)),
        ..Pose::default()
    }
}

fn dynamic(can_sleep: bool) -> BodyKind {
    BodyKind::Dynamic {
        mass: Fx::ONE,
        inertia: Fx::ONE,
        ccd: false,
        can_sleep,
    }
}

fn body(id: u64, kind: BodyKind, pose: Pose, velocity: Velocity) -> PhysicsCommand {
    PhysicsCommand::InsertBody(
        BodyId(id),
        BodyDef {
            kind,
            pose,
            velocity,
        },
    )
}

fn still(id: u64, kind: BodyKind, pose: Pose) -> PhysicsCommand {
    body(id, kind, pose, Velocity::default())
}

fn def(owner: BodyId, shape: ColliderShape, kind: ColliderKind) -> ColliderDef {
    ColliderDef {
        body: owner,
        local_pose: LocalPose::default(),
        shape,
        filter: CollisionFilter::ALL,
        material: Material::default(),
        kind,
    }
}

fn boxed(half_x: Fx, half_y: Fx) -> ColliderShape {
    ColliderShape::Convex(ConvexShape::Box {
        half_extents: Vec2Fx::new(half_x, half_y),
    })
}

fn solid(id: u64, owner: u64, shape: ColliderShape) -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        ColliderId(id),
        def(BodyId(owner), shape, ColliderKind::Solid),
    )
}

fn backend() -> Box<dyn PhysicsBackend> {
    let factory = FixedFactory::default();
    let id = factory.id().clone();
    let mut registry = Registry::default();
    registry.register(id.clone(), &factory).unwrap();
    registry.create(&id, &PhysicsConfig::default()).unwrap()
}

#[derive(Default)]
struct Segments(Vec<DebugSegment>);

impl DebugSink for Segments {
    fn segment(&mut self, segment: DebugSegment) {
        self.0.push(segment);
    }
}

fn drawn(world: &dyn PhysicsBackend) -> Vec<DebugSegment> {
    let mut sink = Segments::default();
    world.debug_draw(DebugFlags::ALL, &mut sink);
    sink.0
}

/// A static anchor (1) holding a swinging, spinning box (2) by a revolute joint, a second box (3)
/// hanging from it by a distance joint, and a box (5) sliding along a static floor (4).
fn group() -> Vec<PhysicsCommand> {
    let swing = Velocity {
        linear: u(0, -3),
        angular: half(),
    };
    let slide = Velocity {
        linear: u(3, 0),
        angular: Fx::ZERO,
    };
    let joint = |id: u64, bodies: [u64; 2], anchors, kind| {
        PhysicsCommand::InsertJoint(
            JointId(id),
            JointDef {
                bodies: bodies.map(BodyId),
                anchors,
                collide_connected: false,
                kind,
            },
        )
    };
    vec![
        still(1, BodyKind::Static, at(0, 20)),
        body(2, dynamic(false), at(3, 20), swing),
        body(3, dynamic(false), at(3, 17), Velocity::default()),
        still(4, BodyKind::Static, at(0, -1)),
        body(5, dynamic(false), at(-6, 1), slide),
        solid(2, 2, boxed(half(), half())),
        solid(3, 3, boxed(half(), half())),
        solid(4, 4, boxed(Fx::from_int(40), Fx::ONE)),
        solid(5, 5, boxed(Fx::ONE, Fx::ONE)),
        joint(1, [1, 2], [Vec2Fx::ZERO, u(-3, 0)], JointKind::Revolute),
        joint(
            2,
            [2, 3],
            [Vec2Fx::ZERO, Vec2Fx::ZERO],
            JointKind::Distance {
                length: Fx::from_int(3),
            },
        ),
    ]
}

fn states(world: &dyn PhysicsBackend) -> Vec<Option<BodyState>> {
    [2, 3, 5].map(|id| world.body(BodyId(id))).to_vec()
}

#[test]
fn parked_bodies_resume_exactly() {
    let mut parked = backend();
    let mut reference = backend();
    for world in [&mut parked, &mut reference] {
        world.step(&group()).unwrap();
        for _ in 0..20 {
            world.step(&[]).unwrap();
        }
    }
    let frozen = states(parked.as_ref());
    let rows = parked.warm_row_counts();
    assert!(
        rows.0 > 0 && rows.1 > 0,
        "the group has no warm rows: {rows:?}"
    );
    let bodies = [2, 3, 5].map(BodyId);
    let park: Vec<_> = bodies.iter().map(|&id| PhysicsCommand::Park(id)).collect();
    parked.step(&park).unwrap();
    for tick in 0..300 {
        if tick > 0 {
            parked.step(&[]).unwrap();
        }
        assert_eq!(
            states(parked.as_ref()),
            frozen,
            "moved at parked tick {tick}"
        );
        assert_eq!(parked.warm_row_counts(), rows);
        assert!(bodies.iter().all(|&id| parked.is_parked(id)));
        assert!(!parked.is_parked(BodyId(1)));
    }

    // Parked states snapshot under `LNPX`, with an `LNFX` payload flagging exactly the parked rows.
    let bytes = parked.snapshot();
    assert_eq!(&bytes[..4], b"LNPX");
    assert_eq!(parked.state_hash(), hash_checkpoint(&bytes));
    let factory = FixedFactory::default();
    let frame = decode_checkpoint(factory.id(), &PhysicsConfig::default(), &bytes).unwrap();
    assert_eq!(&frame.state[..4], b"LNFX");
    let payload = decode_lnfx(frame.state).unwrap();
    let flags: Vec<(u64, bool)> = (payload.bodies.iter())
        .map(|(id, row)| (id.0, row.parked))
        .collect();
    let expected = [(1, false), (2, true), (3, true), (4, false), (5, true)];
    assert_eq!(flags, expected);
    assert!(payload.topology.is_parked(BodyId(2)));

    let unpark: Vec<_> = bodies
        .iter()
        .map(|&id| PhysicsCommand::Unpark(id))
        .collect();
    parked.step(&unpark).unwrap();
    reference.step(&[]).unwrap();
    assert_ne!(states(parked.as_ref()), frozen, "the group did not resume");
    for tick in 0..90 {
        if tick > 0 {
            parked.step(&[]).unwrap();
            reference.step(&[]).unwrap();
        }
        assert_eq!(
            states(parked.as_ref()),
            states(reference.as_ref()),
            "tick {tick}"
        );
        assert_eq!(parked.warm_row_counts(), reference.warm_row_counts());
        assert!(bodies.iter().all(|&id| !parked.is_parked(id)));
    }
    assert_eq!(&parked.snapshot()[..4], b"LNPH");
}

#[test]
fn parked_bodies_are_absent_from_contacts_sensors_and_drawing() {
    // A box parked where it was inserted, with a sensor around it, under a falling box: the
    // falling box moves exactly as in a world without the parked one.
    let floor = [
        still(1, BodyKind::Static, at(0, -1)),
        solid(1, 1, boxed(Fx::from_int(10), Fx::ONE)),
    ];
    let falling = [
        still(4, dynamic(false), at(0, 8)),
        solid(10, 4, boxed(half(), half())),
    ];
    let mut with = floor.to_vec();
    with.extend([
        still(2, dynamic(false), at(0, 3)),
        solid(2, 2, boxed(Fx::ONE, Fx::ONE)),
        PhysicsCommand::InsertCollider(
            ColliderId(3),
            def(
                BodyId(2),
                boxed(Fx::from_int(3), Fx::from_int(3)),
                ColliderKind::Sensor,
            ),
        ),
        PhysicsCommand::Park(BodyId(2)),
    ]);
    with.extend(falling.clone());
    let mut without = floor.to_vec();
    without.extend(falling);
    let (mut parked, mut reference) = (backend(), backend());
    let mut first = [
        parked.step(&with).unwrap(),
        reference.step(&without).unwrap(),
    ];
    let resting = parked.body(BodyId(2)).unwrap();
    let mut crossed = false;
    for tick in 0..120 {
        if tick > 0 {
            first = [parked.step(&[]).unwrap(), reference.step(&[]).unwrap()];
        }
        let [a, b] = &first;
        assert_eq!(a.sensors, b.sensors, "tick {tick}");
        assert_eq!(
            parked.body(BodyId(4)),
            reference.body(BodyId(4)),
            "tick {tick}"
        );
        assert_eq!(parked.body(BodyId(2)), Some(resting));
        assert_eq!(drawn(parked.as_ref()), drawn(reference.as_ref()));
        let at = parked.body(BodyId(4)).unwrap().pose.position;
        crossed |= WorldPos::default().delta_to(at).y < Fx::from_int(2);
    }
    assert!(crossed, "the falling box never passed the parked one");
}

/// A stack of three sleeping-capable boxes on a floor collider `floor` on `owner`.
fn stack(owner: BodyId, floor: ColliderId, shape: ColliderShape) -> Vec<PhysicsCommand> {
    let floor_pose = match shape {
        ColliderShape::TileMap { .. } => Pose::default(),
        _ => Pose {
            position: WorldPos::from_units(Fx::ZERO, half().neg()),
            ..Pose::default()
        },
    };
    let mut commands = Vec::new();
    for id in 1..=3u64 {
        let pose = Pose {
            position: WorldPos::from_units(Fx::ZERO, Fx::from_int(id as i32 - 1).add(half())),
            ..Pose::default()
        };
        commands.push(still(id, dynamic(true), pose));
        commands.push(solid(id, id, boxed(half(), half())));
    }
    commands.push(PhysicsCommand::InsertBody(
        owner,
        BodyDef {
            kind: BodyKind::Static,
            pose: floor_pose,
            velocity: Velocity::default(),
        },
    ));
    commands.push(PhysicsCommand::InsertCollider(
        floor,
        def(owner, shape, ColliderKind::Solid),
    ));
    commands
}

fn asleep_stack(commands: Vec<PhysicsCommand>) -> Box<dyn PhysicsBackend> {
    let mut world = backend();
    world.step(&commands).unwrap();
    for _ in 0..400 {
        world.step(&[]).unwrap();
    }
    let asleep = [1, 2, 3].map(|id| world.body(BodyId(id)).unwrap().sleeping);
    assert_eq!(asleep, [true; 3], "the stack never slept");
    world
}

#[test]
fn parked_bodies_sleep_through_every_wake() {
    let slab = ColliderShape::Convex(ConvexShape::Aabb {
        half_extents: Vec2Fx::new(Fx::from_int(8), half()),
    });
    let tiles = ColliderShape::TileMap {
        bounds: TileRect {
            min: TileCoord { x: -4, y: -1 },
            size: [8, 1],
        },
        solid: (-4..4).map(|x| TileCoord { x, y: -1 }).collect(),
    };
    let key = shape_collider(0, world::shapes::ShapeId(1), 0, 0).unwrap();
    let edit = PhysicsCommand::EditTiles(
        ColliderId(10),
        vec![TileEdit {
            at: TileCoord { x: 3, y: -1 },
            solid: false,
        }],
    );
    let cases = [
        (
            stack(STREAM_BODY, key, slab),
            PhysicsCommand::RemoveCollider(key),
        ),
        (stack(BodyId(10), ColliderId(10), tiles), edit),
    ];
    for (scene, wake) in cases {
        for same_batch in [false, true] {
            let mut world = asleep_stack(scene.clone());
            let top = world.body(BodyId(3)).unwrap();
            let mut batch = vec![PhysicsCommand::Park(BodyId(3))];
            if !same_batch {
                world.step(&batch).unwrap();
                batch.clear();
            }
            batch.push(wake.clone());
            world.step(&batch).unwrap();
            let awake = [1, 2].map(|id| !world.body(BodyId(id)).unwrap().sleeping);
            assert_eq!(awake, [true; 2], "{wake:?} did not wake the stack");
            for _ in 0..30 {
                assert_eq!(
                    world.body(BodyId(3)),
                    Some(top),
                    "{wake:?} reached the parked box"
                );
                assert!(world.is_parked(BodyId(3)));
                world.step(&[]).unwrap();
            }
        }
    }
}

#[test]
fn last_unpark_restores_normal_ticks_after_rejection() {
    use PhysicsCommand::{Park, Unpark};
    let mut world = backend();
    world.step(&[still(1, dynamic(false), at(0, 5))]).unwrap();
    world.step(&[Park(BodyId(1))]).unwrap();
    let before = world.snapshot();
    assert!(world.step(&[Unpark(BodyId(1)), Unpark(BodyId(1))]).is_err());
    assert_eq!(world.snapshot(), before);
    world.step(&[Unpark(BodyId(1))]).unwrap();
    let mut reference = backend();
    reference
        .step(&[still(1, dynamic(false), at(0, 5))])
        .unwrap();
    reference.step(&[Park(BodyId(1))]).unwrap();
    reference.step(&[Unpark(BodyId(1))]).unwrap();
    for _ in 0..5 {
        world.step(&[]).unwrap();
        reference.step(&[]).unwrap();
        assert_eq!(world.snapshot(), reference.snapshot());
        assert_eq!(&world.snapshot()[..4], b"LNPH");
    }
}
