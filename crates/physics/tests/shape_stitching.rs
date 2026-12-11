//! Test 14 (shapes and maps contract, fixed rule 15): abutting filled shapes drop their shared
//! edges and carry ghosts across the seams, and `sync_commands` re-derives neighbors and
//! reconciles the keyed colliders from any starting topology.

use physics::keyed::{STREAM_BODY, shape_collider};
use physics::shapes::{ShapeColliderSettings, ShapePolicy, shape_colliders, sync_commands};
use physics::*;
use std::sync::Arc;
use world::shapes::*;

fn w(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn rect(class: u16, x0: i32, y0: i32, x1: i32, y1: i32) -> Shape {
    let outer = vec![w(x0, y0), w(x1, y0), w(x1, y1), w(x0, y1)];
    let geometry = WorldGeometry::Filled {
        outer,
        holes: vec![],
    };
    Shape::from_world(ShapeClass(class), ShapeFlags::SOLID, 0, geometry).unwrap()
}

/// Every run as (piece, first_segment, points, ghosts), anchor-relative.
type Summary = Vec<(u16, u32, Vec<Vec2Fx>, [Option<Vec2Fx>; 2])>;

fn runs(layer: &ShapeLayer, id: ShapeId) -> Summary {
    let runs = layer.boundary(id).unwrap();
    assert!(
        runs.iter()
            .all(|run| run.sided == Sidedness::One && run.ring == 0)
    );
    runs.into_iter()
        .map(|run| (run.piece, run.first_segment, run.points.to_vec(), run.ghost))
        .collect()
}

const SETTINGS: ShapeColliderSettings = ShapeColliderSettings {
    filter: CollisionFilter::ALL,
    material: Material {
        friction: Fx(3),
        restitution: Fx(0),
    },
};

struct Policy;

impl ShapePolicy for Policy {
    fn collider(&self, _: ShapeClass, _: ShapeFlags) -> Option<ShapeColliderSettings> {
        Some(SETTINGS)
    }
}

/// A scripted world that has applied `history`, one batch per tick.
fn world_after(history: &[Vec<PhysicsCommand>]) -> PhysicsWorld {
    let id = BackendId::new("scripted-sync", 1, 1);
    let mut frames: Vec<scripted::Frame> = history
        .iter()
        .enumerate()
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

fn stream_body() -> PhysicsCommand {
    let pose = Pose {
        position: w(-4, 2),
        rotation: Angle(0),
    };
    PhysicsCommand::InsertBody(
        STREAM_BODY,
        BodyDef {
            kind: BodyKind::Static,
            pose,
            velocity: Velocity::default(),
        },
    )
}

/// Syncs, applies the batch, and checks a second sync has nothing left to do.
fn sync(
    history: &mut Vec<Vec<PhysicsCommand>>,
    layer: &ShapeLayer,
    resident: &dyn Fn(ShapeId) -> bool,
) -> Vec<PhysicsCommand> {
    let batch = sync_commands(&world_after(history), 1, layer, &[], &Policy, resident).unwrap();
    history.push(batch.clone());
    assert!(
        sync_commands(&world_after(history), 1, layer, &[], &Policy, resident)
            .unwrap()
            .is_empty()
    );
    batch
}

/// The layer's keyed colliders in a world, which must equal every resident shape's colliders.
fn check(history: &[Vec<PhysicsCommand>], layer: &ShapeLayer, resident: &dyn Fn(ShapeId) -> bool) {
    let world = world_after(history);
    let topology = world.topology().unwrap();
    let origin = w(-4, 2);
    for (id, _) in layer.iter() {
        for (key, def) in shape_colliders(1, layer, id, &Policy, origin).unwrap() {
            let held = topology.collider(key);
            assert_eq!(held, resident(id).then_some(&def), "{id:?} {key:?}");
        }
    }
}

#[test]
fn abutting_shapes_stitch_and_reconcile() {
    // Two squares sharing x = 10: the shared edge drops, runs split at vertex 0, and the run ends
    // at the seam take the neighbor's continuing point as their ghost.
    let mut layer = ShapeLayer::new();
    let (a, _) = layer.insert(rect(1, 0, 0, 10, 10)).unwrap();
    let (b, _) = layer.insert(rect(1, 10, 0, 20, 10)).unwrap();
    let expected_a = vec![
        (
            0,
            0,
            vec![v(0, 0), v(10, 0)],
            [Some(v(0, 10)), Some(v(20, 0))],
        ),
        (
            1,
            2,
            vec![v(10, 10), v(0, 10), v(0, 0)],
            [Some(v(20, 10)), Some(v(10, 0))],
        ),
    ];
    assert_eq!(runs(&layer, a), expected_a);
    let expected_b = vec![(
        0,
        0,
        vec![v(0, 0), v(10, 0), v(10, 10), v(0, 10)],
        [Some(v(-10, 0)), Some(v(-10, 10))],
    )];
    assert_eq!(runs(&layer, b), expected_b);

    // A different class, and a T-junction, stitch nothing: closed runs.
    let mut apart = ShapeLayer::new();
    let (c, _) = apart.insert(rect(1, 0, 0, 10, 10)).unwrap();
    apart.insert(rect(2, 10, 0, 20, 10)).unwrap();
    let (t, _) = apart.insert(rect(1, 10, 10, 20, 30)).unwrap();
    for id in [c, t] {
        let runs = apart.boundary(id).unwrap();
        assert!(runs.len() == 1 && runs[0].closed && runs[0].ghost == [None, None]);
    }

    // A 500-unit shared edge: subdivided parts drop together, pieces follow segment order, and
    // the ghosts are the adjacent subdivided points across the seam.
    let mut long = ShapeLayer::new();
    let (low, _) = long.insert(rect(1, 0, 100, 500, 200)).unwrap();
    let (high, _) = long.insert(rect(1, 0, 200, 500, 600)).unwrap();
    let low_runs = runs(&long, low);
    assert_eq!(low_runs.len(), 2);
    assert_eq!(
        (low_runs[0].0, low_runs[0].1, low_runs[0].2.len()),
        (0, 0, 6)
    );
    assert_eq!(low_runs[0].3, [Some(v(0, 100)), Some(v(500, 200))]);
    assert_eq!(
        low_runs[1],
        (
            1,
            9,
            vec![v(0, 100), v(0, 0)],
            [Some(v(0, 200)), Some(v(125, 0))]
        )
    );
    let high_runs = runs(&long, high);
    assert_eq!(high_runs.len(), 1);
    assert_eq!((high_runs[0].1, high_runs[0].2.len()), (4, 13));
    assert_eq!(high_runs[0].3, [Some(v(500, -100)), Some(v(0, -100))]);

    // Four squares around a shared corner: the pinch vertex never ends a run, and every outer
    // corner of the 2 x 2 block splits at vertex 0 with ghosts on both sides.
    let mut four = ShapeLayer::new();
    let (q1, _) = four.insert(rect(1, 0, 0, 10, 10)).unwrap();
    for (x, y) in [(10, 0), (0, 10), (10, 10)] {
        four.insert(rect(1, x, y, x + 10, y + 10)).unwrap();
    }
    let expected_q1 = vec![
        (
            0,
            0,
            vec![v(0, 0), v(10, 0)],
            [Some(v(0, 10)), Some(v(20, 0))],
        ),
        (
            1,
            3,
            vec![v(0, 10), v(0, 0)],
            [Some(v(0, 20)), Some(v(10, 0))],
        ),
    ];
    assert_eq!(runs(&four, q1), expected_q1);
    let segments: usize = four
        .iter()
        .map(|(id, _)| runs(&four, id).iter().map(|r| r.2.len() - 1).sum::<usize>())
        .sum();
    assert_eq!(segments, 8);

    // sync_commands: inserts every resident shape's colliders, then reconciles after edits.
    let all = |_: ShapeId| true;
    let mut history = vec![vec![stream_body()]];
    let first = sync(&mut history, &layer, &all);
    let inserted: Vec<ColliderId> = first
        .iter()
        .map(|c| match c {
            PhysicsCommand::InsertCollider(id, _) => *id,
            other => panic!("{other:?}"),
        })
        .collect();
    let key = |s, piece| shape_collider(1, s, 0, piece).unwrap();
    assert_eq!(inserted, [key(a, 0), key(a, 1), key(b, 0)]);
    check(&history, &layer, &all);
    // Removing B heals A into one closed loop: its old pieces go and piece 0 comes back changed.
    layer.remove(b).unwrap();
    let batch = sync(&mut history, &layer, &all);
    assert_eq!(batch.len(), 4);
    assert!(matches!(batch[3], PhysicsCommand::InsertCollider(id, _) if id == key(a, 0)));
    check(&history, &layer, &all);

    // A shape whose every edge is shared has no collider, and heals when a neighbor goes.
    let mut plus = ShapeLayer::new();
    let (middle, _) = plus.insert(rect(1, 10, 10, 20, 20)).unwrap();
    let mut around = Vec::new();
    for (x, y) in [(0, 10), (20, 10), (10, 0), (10, 20)] {
        around.push(plus.insert(rect(1, x, y, x + 10, y + 10)).unwrap().0);
    }
    assert!(plus.boundary(middle).unwrap().is_empty());
    let mut history = vec![vec![stream_body()]];
    sync(&mut history, &plus, &all);
    check(&history, &plus, &all);
    plus.remove(around[3]).unwrap();
    sync(&mut history, &plus, &all);
    assert_eq!(plus.boundary(middle).unwrap().len(), 1);
    check(&history, &plus, &all);
    // Residency decides: a shape that leaves loses its colliders.
    let some = |id: ShapeId| id != around[0];
    sync(&mut history, &plus, &some);
    check(&history, &plus, &some);

    // From any starting topology: stale, wrong and foreign colliders all converge, and other
    // layers and unkeyed colliders are left alone.
    let mut wrong = shape_colliders(1, &plus, middle, &Policy, w(-4, 2))
        .unwrap()
        .remove(0)
        .1;
    wrong.material.friction = Fx(99);
    let mut stale = wrong.clone();
    stale.local_pose.offset = v(1, 1);
    let foreign = shape_collider(2, middle, 0, 0).unwrap();
    let setup = vec![
        stream_body(),
        PhysicsCommand::InsertCollider(shape_collider(1, middle, 0, 0).unwrap(), wrong.clone()),
        PhysicsCommand::InsertCollider(shape_collider(1, ShapeId(77), 3, 2).unwrap(), stale),
        PhysicsCommand::InsertCollider(foreign, wrong.clone()),
    ];
    let mut history = vec![setup];
    sync(&mut history, &plus, &some);
    check(&history, &plus, &some);
    let world = world_after(&history);
    assert_eq!(world.topology().unwrap().collider(foreign), Some(&wrong));
    assert_eq!(
        world
            .topology()
            .unwrap()
            .collider(shape_collider(1, ShapeId(77), 3, 2).unwrap()),
        None
    );

    // Unknown edited shapes and a missing stream body are errors.
    let changed = [ShapeChange::Added(ShapeId(500))];
    assert_eq!(
        sync_commands(&world, 1, &plus, &changed, &Policy, &all),
        Err(PhysicsError::InvalidValue("unknown shape"))
    );
    let bare = world_after(&[]);
    assert_eq!(
        sync_commands(&bare, 1, &plus, &[], &Policy, &all),
        Err(PhysicsError::MissingBody(STREAM_BODY))
    );
}
