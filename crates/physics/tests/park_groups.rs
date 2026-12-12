//! Test 40, part b (shapes and maps contract, fixed rule 13): the simulated area. Grown bounds use
//! the body's exact radius plus `max_motion`; groups close over joints between considered bodies and
//! over overlapping grown bounds; a group parks whole when it leaves the resident chunks and
//! unparks when it returns; unparkable members, `keep`, game commands and game parks hold a group
//! as it is; statics and keyed bodies never park. Poses come from a scripted world.

use physics::keyed::KEYED;
use physics::stream::*;
use physics::*;
use std::collections::BTreeSet;
use std::sync::Arc;
use world::ChunkCoord;

fn body(id: u64, kind: BodyKind, x: i32, y: i32) -> PhysicsCommand {
    PhysicsCommand::InsertBody(
        BodyId(id),
        BodyDef {
            kind,
            pose: Pose {
                position: WorldPos::from_units(Fx::from_int(x), Fx::from_int(y)),
                rotation: Angle(0),
            },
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

fn collider(id: u64, owner: u64, shape: ColliderShape, offset: i32) -> PhysicsCommand {
    PhysicsCommand::InsertCollider(
        ColliderId(id),
        ColliderDef {
            body: BodyId(owner),
            local_pose: LocalPose {
                offset: Vec2Fx::new(Fx::from_int(offset), Fx::from_int(offset)),
                rotation: Angle(0),
            },
            shape,
            filter: CollisionFilter::ALL,
            material: Material::default(),
            kind: ColliderKind::Solid,
        },
    )
}

/// A unit box (radius 2 units, so grown bounds of 66 units on each side).
fn unit(id: u64, owner: u64) -> PhysicsCommand {
    let shape = ConvexShape::Box {
        half_extents: Vec2Fx::new(Fx::ONE, Fx::ONE),
    };
    collider(id, owner, ColliderShape::Convex(shape), 0)
}

fn joint(id: u64, a: u64, b: u64) -> PhysicsCommand {
    PhysicsCommand::InsertJoint(
        JointId(id),
        JointDef {
            bodies: [BodyId(a), BodyId(b)],
            anchors: [Vec2Fx::ZERO, Vec2Fx::ZERO],
            collide_connected: false,
            kind: JointKind::Revolute,
        },
    )
}

/// A scripted world that has applied `history`, one batch per tick.
fn world_after(history: &[Vec<PhysicsCommand>]) -> PhysicsWorld {
    let id = BackendId::new("scripted-park", 1, 1);
    let mut frames: Vec<scripted::Frame> = (history.iter().enumerate())
        .map(|(i, commands)| scripted::Frame {
            transitions: vec![scripted::Transition {
                commands: commands.clone(),
                next: i as u32 + 1,
            }],
            ..Default::default()
        })
        .collect();
    frames.push(scripted::Frame::default());
    let factory = scripted::ScriptedFactory::new(id.clone(), frames).unwrap();
    let mut world = PhysicsWorld::new(Arc::new(factory), id, PhysicsConfig::default()).unwrap();
    for commands in history {
        world.step(commands).unwrap();
    }
    world
}

/// Chunks `lo..=hi` on both axes.
fn square(lo: i32, hi: i32) -> BTreeSet<ChunkCoord> {
    (lo..=hi)
        .flat_map(|x| (lo..=hi).map(move |y| ChunkCoord { x, y }))
        .collect()
}

/// Chunks `x0..=x1` by `y0..=y1`.
fn rect(x0: i32, x1: i32, y0: i32, y1: i32) -> BTreeSet<ChunkCoord> {
    (x0..=x1)
        .flat_map(|x| (y0..=y1).map(move |y| ChunkCoord { x, y }))
        .collect()
}

fn ids(list: &[u64]) -> Vec<BodyId> {
    list.iter().copied().map(BodyId).collect()
}

fn state(list: &[u64]) -> StreamState {
    StreamState {
        parked: list.iter().copied().map(BodyId).collect(),
    }
}

/// Runs the decision and returns `(parks, unparks, parked state)`.
fn decide(
    history: &[Vec<PhysicsCommand>],
    game: &[PhysicsCommand],
    resident: &BTreeSet<ChunkCoord>,
    owned: &StreamState,
    keep: &[u64],
) -> (Vec<BodyId>, Vec<BodyId>, StreamState) {
    let keep = keep.iter().copied().map(BodyId).collect();
    let world = world_after(history);
    let changes = park_changes(&world, game, resident, owned, &keep).unwrap();
    (changes.parks, changes.unparks, changes.state)
}

#[test]
fn simulated_area_selects_park_groups() {
    let none = StreamState::default();
    // A unit box at the origin: grown bounds -66..=66 units touch chunks -5..=4.
    let lone = vec![vec![body(1, dynamic(), 0, 0), unit(1, 1)]];
    assert_eq!(
        decide(&lone, &[], &square(-5, 4), &none, &[]),
        (vec![], vec![], none.clone())
    );
    let parked = (ids(&[1]), vec![], state(&[1]));
    assert_eq!(decide(&lone, &[], &square(-4, 4), &none, &[]), parked);
    assert_eq!(decide(&lone, &[], &square(-5, 3), &none, &[]), parked);
    // `keep` holds it.
    assert_eq!(decide(&lone, &[], &BTreeSet::new(), &none, &[1]).0, vec![]);

    // The radius is exact: a 128-unit box at local offset (128, 128) reaches 363 units, so its
    // grown bounds at (5, 5) are -422..=432 units, closed, which touch chunk 27.
    let big = ConvexShape::Box {
        half_extents: Vec2Fx::new(Fx::from_int(128), Fx::from_int(128)),
    };
    let reach = vec![vec![
        body(1, dynamic(), 5, 5),
        collider(1, 1, ColliderShape::Convex(big), 128),
    ]];
    assert_eq!(decide(&reach, &[], &square(-27, 27), &none, &[]).0, vec![]);
    assert_eq!(
        decide(&reach, &[], &square(-27, 26), &none, &[]).0,
        ids(&[1])
    );

    // A pendulum and a hinged door on static anchors park alone: joints to statics add no edge.
    let mut anchored = vec![
        body(1, BodyKind::Static, 0, 0),
        body(2, dynamic(), 0, -3),
        body(3, BodyKind::Static, 400, 0),
        body(4, dynamic(), 402, 0),
    ];
    anchored.extend([unit(1, 2), unit(2, 4), joint(1, 1, 2), joint(2, 3, 4)]);
    let anchored = vec![anchored];
    let near = square(-6, 4);
    assert_eq!(decide(&anchored, &[], &near, &none, &[]).0, ids(&[4]));
    let both = decide(&anchored, &[], &BTreeSet::new(), &none, &[]);
    assert_eq!((both.0, both.2), (ids(&[2, 4]), state(&[2, 4])));

    // Joint closure: two dynamic bodies 300 units apart park together, in ascending order, and a
    // `keep` on either holds both. Proximity closure: overlapping grown bounds join a group.
    let mut chained = vec![
        body(1, dynamic(), 0, 0),
        body(2, dynamic(), 300, 0),
        body(3, dynamic(), -100, 0),
        body(4, dynamic(), -300, 0),
    ];
    chained.extend([
        unit(1, 1),
        unit(2, 2),
        unit(3, 3),
        unit(4, 4),
        joint(1, 1, 2),
    ]);
    let chained = vec![chained];
    let home = rect(-23, 4, -5, 4);
    assert_eq!(decide(&chained, &[], &home, &none, &[]).0, ids(&[1, 2, 3]));
    assert_eq!(decide(&chained, &[], &home, &none, &[2]).0, vec![]);
    assert_eq!(
        decide(&chained, &[], &square(-30, 30), &none, &[]).0,
        vec![]
    );
    let far = decide(&chained, &[], &rect(-30, -8, -5, 4), &none, &[]);
    assert_eq!(far.0, ids(&[1, 2, 3]));

    // A group joined to an unparkable body (here a kinematic body carrying an edge) stays
    // simulated; statics and keyed bodies are never considered.
    let edge = ColliderShape::Edge(EdgeShape {
        a: Vec2Fx::ZERO,
        b: Vec2Fx::new(Fx::from_int(4), Fx::ZERO),
        ghost: [None, None],
        sided: Sidedness::Two,
    });
    let mut mixed = vec![
        body(1, BodyKind::Kinematic, 0, 0),
        body(2, dynamic(), 50, 0),
        body(3, BodyKind::Static, 900, 900),
        body(4, dynamic(), 900, 0),
        body(KEYED | 7, BodyKind::Kinematic, 0, 900),
    ];
    mixed.extend([collider(1, 1, edge, 0), unit(2, 2), unit(3, 3), unit(4, 4)]);
    let mixed = vec![mixed];
    let all_out = decide(&mixed, &[], &BTreeSet::new(), &none, &[]);
    assert_eq!(all_out.0, ids(&[4]));

    // Unparking: an adapter park whose bounds are resident again comes back; parks the game
    // removed or unparked leave the state; a game park is never touched.
    let mut history = chained.clone();
    history.push(vec![PhysicsCommand::Park(BodyId(4))]);
    let owned = state(&[4]);
    let back = decide(&history, &[], &square(-30, 30), &owned, &[]);
    assert_eq!(back, (vec![], ids(&[4]), none.clone()));
    let away = square(30, 40);
    let gone = decide(
        &history,
        &[PhysicsCommand::RemoveBody(BodyId(4))],
        &away,
        &owned,
        &[],
    );
    assert_eq!(gone, (ids(&[1, 2, 3]), vec![], state(&[1, 2, 3])));
    let freed = decide(
        &history,
        &[PhysicsCommand::Unpark(BodyId(4))],
        &away,
        &owned,
        &[],
    );
    assert_eq!(freed, (ids(&[1, 2, 3]), vec![], state(&[1, 2, 3])));
    let theirs = decide(&history, &[], &square(-30, 30), &none, &[]);
    assert_eq!(theirs, (vec![], vec![], none.clone()));

    // A group holding a game-parked body, or named by a game command, stays as it is this tick.
    let mut joined = chained.clone();
    joined.push(vec![body(5, dynamic(), -280, 0), unit(5, 5)]);
    joined.push(vec![PhysicsCommand::Park(BodyId(5))]);
    let held = decide(&joined, &[], &BTreeSet::new(), &none, &[]);
    assert_eq!(held.0, ids(&[1, 2, 3]));
    let named = [PhysicsCommand::SetVelocity(BodyId(3), Velocity::default())];
    assert_eq!(decide(&chained, &named, &home, &none, &[]).0, vec![]);
    let insert = [body(9, dynamic(), 0, 10)];
    assert_eq!(decide(&chained, &insert, &home, &none, &[]).0, vec![]);
    let returning = decide(&history, &named, &square(-30, 30), &owned, &[]);
    assert_eq!(returning, (vec![], ids(&[4]), none));
}
