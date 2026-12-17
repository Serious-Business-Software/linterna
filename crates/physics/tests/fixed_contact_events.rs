//! Contact begin and end events for solid solver contacts (QW2-1).

use physics::*;

fn pose(x: i32, y: i32) -> Pose {
    Pose {
        position: WorldPos::from_units(Fx::from_int(x), Fx::from_int(y)),
        ..Pose::default()
    }
}

fn body(id: u64, kind: BodyKind, at: Pose) -> PhysicsCommand {
    PhysicsCommand::InsertBody(
        BodyId(id),
        BodyDef {
            kind,
            pose: at,
            velocity: Velocity::default(),
        },
    )
}

fn dynamic() -> BodyKind {
    BodyKind::Dynamic {
        mass: Fx::ONE,
        inertia: Fx::ONE,
        ccd: false,
        can_sleep: true,
    }
}

fn collider(id: u64, owner: u64, shape: ConvexShape, kind: ColliderKind) -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        ColliderId(id),
        ColliderDef {
            body: BodyId(owner),
            local_pose: LocalPose::default(),
            shape: ColliderShape::Convex(shape),
            filter: CollisionFilter::ALL,
            material: Material {
                friction: Fx::ONE,
                restitution: Fx::ZERO,
            },
            kind,
        },
    )
}

fn half_box() -> ConvexShape {
    ConvexShape::Box {
        half_extents: Vec2Fx::new(Fx::ONE.div(Fx::from_int(2)), Fx::ONE.div(Fx::from_int(2))),
    }
}

fn backend() -> Box<dyn PhysicsBackend> {
    let factory = FixedFactory::default();
    let id = factory.id().clone();
    let mut registry = Registry::default();
    registry.register(id.clone(), &factory).unwrap();
    registry.create(&id, &PhysicsConfig::default()).unwrap()
}

/// A static floor (collider 1, top surface at y = -0.5) and two boxes dropped beside each other
/// from the same height (colliders 2 and 3).
fn scene() -> Vec<PhysicsCommand> {
    vec![
        body(1, BodyKind::Static, pose(0, -1)),
        collider(
            1,
            1,
            ConvexShape::Aabb {
                half_extents: Vec2Fx::new(Fx::from_int(8), Fx::ONE.div(Fx::from_int(2))),
            },
            ColliderKind::Solid,
        ),
        body(2, dynamic(), pose(-3, 2)),
        collider(2, 2, half_box(), ColliderKind::Solid),
        body(3, dynamic(), pose(3, 2)),
        collider(3, 3, half_box(), ColliderKind::Solid),
    ]
}

fn run(world: &mut dyn PhysicsBackend, ticks: u32) -> Vec<(u64, ContactEvent)> {
    let mut events = Vec::new();
    for _ in 0..ticks {
        let result = world.step(&[]).unwrap();
        events.extend(result.contacts.into_iter().map(|e| (result.tick, e)));
    }
    events
}

#[test]
fn resting_contacts_begin_once_in_sorted_order_with_an_upward_normal() {
    let mut world = backend();
    let first = world.step(&scene()).unwrap();
    assert!(first.contacts.is_empty(), "nothing touches at tick 1");
    let events = run(world.as_mut(), 240);
    let pairs: Vec<([ColliderId; 2], ContactEdge)> =
        events.iter().map(|(_, e)| (e.pair, e.edge)).collect();
    assert_eq!(
        pairs,
        vec![
            ([ColliderId(1), ColliderId(2)], ContactEdge::Begin),
            ([ColliderId(1), ColliderId(3)], ContactEdge::Begin),
        ],
        "each resting box begins exactly once, sorted by ascending collider IDs: {events:?}"
    );
    assert_eq!(events[0].0, events[1].0, "both land on the same tick");
    for (_, event) in &events {
        assert_eq!(
            event.normal,
            Some(Vec2Fx::new(Fx::ZERO, Fx::ONE)),
            "the normal points from pair[0] (the floor) toward pair[1] (the box)"
        );
        let point = event.point.expect("a begin carries a contact point");
        let y = WorldPos::default().delta_to(point).y;
        let floor_top = Fx::ONE.div(Fx::from_int(2)).neg();
        assert!(
            y.sub(floor_top).raw().abs() < 2048,
            "point on the floor top: {point:?}"
        );
    }
    assert!(
        world.body(BodyId(2)).unwrap().sleeping,
        "the box settles to sleep"
    );
}

#[test]
fn separation_and_removal_end_each_contact_once() {
    let mut world = backend();
    world.step(&scene()).unwrap();
    run(world.as_mut(), 120);
    let lift = world
        .step(&[PhysicsCommand::SetVelocity(
            BodyId(2),
            Velocity {
                linear: Vec2Fx::new(Fx::ZERO, Fx::from_int(8)),
                angular: Fx::ZERO,
            },
        )])
        .unwrap();
    let mut events: Vec<ContactEvent> = lift.contacts;
    for _ in 0..10 {
        events.extend(world.step(&[]).unwrap().contacts);
    }
    let ends: Vec<_> = events.iter().map(|e| (e.pair, e.edge)).collect();
    assert_eq!(
        ends,
        vec![([ColliderId(1), ColliderId(2)], ContactEdge::End)],
        "lifting box 2 ends its contact once, box 3 stays quiet: {events:?}"
    );
    assert_eq!(events[0].normal, None);
    assert_eq!(events[0].point, None);

    let removed = world
        .step(&[PhysicsCommand::RemoveBody(BodyId(3))])
        .unwrap();
    assert_eq!(
        removed
            .contacts
            .iter()
            .map(|e| (e.pair, e.edge))
            .collect::<Vec<_>>(),
        vec![([ColliderId(1), ColliderId(3)], ContactEdge::End)]
    );
}

#[test]
fn sensors_never_emit_contact_events() {
    let mut world = backend();
    let mut commands = scene();
    commands.push(body(4, BodyKind::Static, pose(0, 0)));
    commands.push(collider(
        4,
        4,
        ConvexShape::Aabb {
            half_extents: Vec2Fx::new(Fx::from_int(8), Fx::from_int(4)),
        },
        ColliderKind::Sensor,
    ));
    world.step(&commands).unwrap();
    let events = run(world.as_mut(), 120);
    assert!(
        events.iter().all(|(_, e)| !e.pair.contains(&ColliderId(4))),
        "{events:?}"
    );
    assert_eq!(events.len(), 2);
}

#[test]
fn restored_checkpoint_continues_with_the_same_contact_events() {
    let mut world = backend();
    world.step(&scene()).unwrap();
    run(world.as_mut(), 20);
    let saved = world.snapshot();
    let original = run(world.as_mut(), 200);
    assert_eq!(original.len(), 2);

    let mut restored = backend();
    restored.restore(&saved).unwrap();
    assert_eq!(run(restored.as_mut(), 200), original);

    let mut late = backend();
    late.step(&scene()).unwrap();
    run(late.as_mut(), 200);
    let resting = late.snapshot();
    let mut again = backend();
    again.restore(&resting).unwrap();
    assert!(
        run(again.as_mut(), 30).is_empty(),
        "a restored resting contact does not begin again"
    );
}
