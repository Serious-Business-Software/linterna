//! Test 31 (shapes and maps contract, fixed rule 8 and SA-16): `ShapeLayer::cut` under a sleeping
//! stack wakes it through `sync_commands` and lets it fall through the hole; untouched targets keep
//! their IDs, the piece holding the first vertex keeps the target's ID, a failing target leaves the
//! layer unchanged, and polylines are clipped (a closed loop cut once becomes one open polyline).

use physics::keyed::STREAM_BODY;
use physics::shapes::{ShapeColliderSettings, ShapePolicy, sync_commands};
use physics::*;
use std::sync::Arc;
use world::shapes::*;

fn units(v: i32) -> Fx {
    Fx::from_int(v)
}

fn w(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(units(x), units(y))
}

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(units(x), units(y))
}

fn filled(outer: &[(i32, i32)], holes: &[&[(i32, i32)]]) -> Shape {
    let ring = |points: &[(i32, i32)]| points.iter().map(|&(x, y)| w(x, y)).collect();
    let geometry = WorldGeometry::Filled {
        outer: ring(outer),
        holes: holes.iter().map(|hole| ring(hole)).collect(),
    };
    Shape::from_world(ShapeClass(1), ShapeFlags::SOLID, 7, geometry).unwrap()
}

fn rect(x0: i32, y0: i32, x1: i32, y1: i32) -> Shape {
    filled(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1)], &[])
}

fn line(points: &[(i32, i32)], closed: bool, ghost: [Option<(i32, i32)>; 2]) -> Shape {
    let geometry = WorldGeometry::Polyline {
        points: points.iter().map(|&(x, y)| w(x, y)).collect(),
        closed,
        ghost: ghost.map(|g| g.map(|(x, y)| w(x, y))),
    };
    Shape::from_world(ShapeClass(2), ShapeFlags::ONE_SIDED, 0, geometry).unwrap()
}

/// A box cutter from `(x0, y0)` to `(x1, y1)`, relative to the cut position.
fn square(x0: i32, y0: i32, x1: i32, y1: i32) -> Cutter {
    Cutter::Convex(vec![v(x0, y0), v(x1, y0), v(x1, y1), v(x0, y1)])
}

/// A shape's points in world units, as `(x, y)` pairs.
fn outline(shape: &Shape) -> Vec<(i32, i32)> {
    let anchor = WorldPos::from_units(Fx::ZERO, Fx::ZERO).delta_to(shape.anchor);
    let points: Vec<Vec2Fx> = match &shape.geometry {
        ShapeGeometry::Filled { outer, .. } => outer.to_vec(),
        ShapeGeometry::Polyline { points, .. } => points.to_vec(),
    };
    let unit = |f: Fx| f.raw() / Fx::ONE.raw();
    points
        .iter()
        .map(|p| (unit(anchor.x.add(p.x)), unit(anchor.y.add(p.y))))
        .collect()
}

struct Policy;

impl ShapePolicy for Policy {
    fn collider(&self, _: ShapeClass, flags: ShapeFlags) -> Option<ShapeColliderSettings> {
        flags
            .contains(ShapeFlags::SOLID)
            .then_some(ShapeColliderSettings {
                filter: CollisionFilter::ALL,
                material: Material {
                    friction: Fx::ONE.div(units(2)),
                    restitution: Fx::ZERO,
                },
            })
    }
}

fn unit_box(id: u64, y: i32) -> [PhysicsCommand; 2] {
    let body = BodyId(id);
    let half = Fx::ONE.div(units(2));
    [
        PhysicsCommand::InsertBody(
            body,
            BodyDef {
                kind: BodyKind::Dynamic {
                    mass: Fx::ONE,
                    inertia: Fx::ONE,
                    ccd: false,
                    can_sleep: true,
                },
                pose: Pose {
                    position: WorldPos::from_units(Fx::ZERO, units(y).add(half)),
                    rotation: Angle(0),
                },
                velocity: Velocity::default(),
            },
        ),
        PhysicsCommand::InsertCollider(
            ColliderId(id),
            ColliderDef {
                body,
                local_pose: LocalPose::default(),
                shape: ColliderShape::Convex(ConvexShape::Box {
                    half_extents: Vec2Fx::new(half, half),
                }),
                filter: CollisionFilter::ALL,
                material: Material {
                    friction: Fx::ONE.div(units(2)),
                    restitution: Fx::ZERO,
                },
                kind: ColliderKind::Solid,
            },
        ),
    ]
}

fn height(world: &PhysicsWorld, id: u64) -> Fx {
    let position = world.body(BodyId(id)).unwrap().pose.position;
    WorldPos::from_units(Fx::ZERO, Fx::ZERO)
        .delta_to(position)
        .y
}

#[test]
fn cutting_terrain_keeps_ids_and_drops_bodies() {
    // A sleeping stack of two non-CCD boxes on a slab: cutting a hole under it wakes it through
    // the layer's sync, and it falls through.
    let mut layer = ShapeLayer::new();
    let (slab, added) = layer.insert(rect(-10, -2, 10, 0)).unwrap();
    let (far, _) = layer.insert(rect(40, -2, 50, 0)).unwrap();
    let factory = FixedFactory::default();
    let id = factory.id().clone();
    let mut world = PhysicsWorld::new(Arc::new(factory), id, PhysicsConfig::default()).unwrap();
    world
        .step(&[PhysicsCommand::InsertBody(
            STREAM_BODY,
            BodyDef {
                kind: BodyKind::Static,
                pose: Pose::default(),
                velocity: Velocity::default(),
            },
        )])
        .unwrap();
    let all = |_: ShapeId| true;
    let mut setup = sync_commands(&world, 0, &layer, &[added], &Policy, &all).unwrap();
    setup.extend(unit_box(1, 0));
    setup.extend(unit_box(2, 1));
    world.step(&setup).unwrap();
    let asleep = |world: &PhysicsWorld| (1..=2).all(|id| world.body(BodyId(id)).unwrap().sleeping);
    for _ in 0..600 {
        if asleep(&world) {
            break;
        }
        world.step(&[]).unwrap();
    }
    assert!(asleep(&world), "the stack never slept");
    assert!(height(&world, 1) > Fx::ZERO);

    let changes = layer
        .cut(&square(-2, -3, 2, 1), w(0, 0), &ShapeFilter::ALL, 0)
        .unwrap();
    let right = ShapeId(far.0 + 1);
    assert_eq!(
        changes,
        [ShapeChange::Replaced(slab), ShapeChange::Added(right)]
    );
    assert_eq!(
        outline(layer.get(slab).unwrap()),
        [(-10, -2), (-2, -2), (-2, 0), (-10, 0)]
    );
    assert_eq!(
        outline(layer.get(right).unwrap()),
        [(2, -2), (10, -2), (10, 0), (2, 0)]
    );
    assert_eq!(layer.get(far), Some(&rect(40, -2, 50, 0)));
    assert_eq!(layer.get(slab).unwrap().data, 7);
    let batch = sync_commands(&world, 0, &layer, &changes, &Policy, &all).unwrap();
    world.step(&batch).unwrap();
    assert!(
        (1..=2).all(|id| !world.body(BodyId(id)).unwrap().sleeping),
        "the cut left the stack asleep"
    );
    for _ in 0..60 {
        world.step(&[]).unwrap();
    }
    assert!(
        (1..=2).all(|id| height(&world, id) < units(-2)),
        "the stack did not fall through the hole"
    );

    // A cutter touching a target from outside, or missing it, changes nothing and reports
    // nothing; a filter that excludes the target protects it.
    let mut layer = ShapeLayer::new();
    let (a, _) = layer.insert(rect(0, 0, 10, 10)).unwrap();
    let before = layer.clone();
    for at in [w(-4, 0), w(-4, -4), w(20, 20)] {
        assert_eq!(
            layer.cut(&square(0, 0, 4, 4), at, &ShapeFilter::ALL, 0),
            Ok(vec![])
        );
    }
    let skip = ShapeFilter {
        exclude: ShapeFlags::SOLID,
        ..ShapeFilter::ALL
    };
    assert_eq!(
        layer.cut(&square(0, 0, 4, 4), w(2, 2), &skip, 0),
        Ok(vec![])
    );
    assert_eq!(layer, before);

    // A cutter inside the target leaves one piece with a new hole under the same ID.
    let changes = layer
        .cut(&square(0, 0, 2, 2), w(4, 4), &ShapeFilter::ALL, 0)
        .unwrap();
    assert_eq!(changes, [ShapeChange::Replaced(a)]);
    assert_eq!(
        layer.get(a),
        Some(&filled(
            &[(0, 0), (10, 0), (10, 10), (0, 10)],
            &[&[(4, 4), (4, 6), (6, 6), (6, 4)]]
        ))
    );

    // Cutting away the first vertex's corner: no piece holds (0, 0), so the target is removed
    // and its remains get a new ID. Cutting a target away entirely removes it.
    let mut layer = ShapeLayer::new();
    let (a, _) = layer.insert(rect(0, 0, 10, 10)).unwrap();
    let (b, _) = layer.insert(rect(20, 0, 22, 2)).unwrap();
    let changes = layer
        .cut(&square(-1, -1, 4, 11), w(0, 0), &ShapeFilter::ALL, 0)
        .unwrap();
    assert_eq!(
        changes,
        [ShapeChange::Removed(a), ShapeChange::Added(ShapeId(3))]
    );
    assert_eq!(layer.get(ShapeId(3)), Some(&rect(4, 0, 10, 10)));
    let changes = layer
        .cut(&square(-1, -1, 4, 4), w(20, 0), &ShapeFilter::ALL, 0)
        .unwrap();
    assert_eq!(changes, [ShapeChange::Removed(b)]);

    // A band across two targets splits each; new IDs follow target order, then first-vertex
    // order. Pieces under `min_area_raw` are dropped.
    let mut layer = ShapeLayer::new();
    let (a, _) = layer.insert(rect(0, 0, 10, 10)).unwrap();
    let (b, _) = layer.insert(rect(20, 0, 30, 10)).unwrap();
    let band = square(-1, 0, 40, 2);
    let changes = layer.cut(&band, w(0, 4), &ShapeFilter::ALL, 0).unwrap();
    assert_eq!(
        changes,
        [
            ShapeChange::Replaced(a),
            ShapeChange::Added(ShapeId(3)),
            ShapeChange::Replaced(b),
            ShapeChange::Added(ShapeId(4)),
        ]
    );
    assert_eq!(layer.get(a), Some(&rect(0, 0, 10, 4)));
    assert_eq!(layer.get(ShapeId(3)), Some(&rect(0, 6, 10, 10)));
    let one_unit = i64::from(Fx::ONE.raw()) * i64::from(Fx::ONE.raw());
    let changes = layer
        .cut(
            &square(-1, -1, 12, 3),
            w(0, 0),
            &ShapeFilter::ALL,
            41 * one_unit,
        )
        .unwrap();
    assert_eq!(changes, [ShapeChange::Removed(a)]);

    // Atomic failure: the first target (overlapping the second) is cut away cleanly, but the
    // second would get a new hole touching its old one at (4, 4), which no repair can fix, so
    // nothing changes.
    let mut layer = ShapeLayer::new();
    layer.insert(rect(2, 2, 3, 3)).unwrap();
    let (holed, _) = layer
        .insert(filled(
            &[(0, 0), (10, 0), (10, 10), (0, 10)],
            &[&[(4, 4), (4, 6), (6, 6), (6, 4)]],
        ))
        .unwrap();
    let before = layer.clone();
    assert_eq!(
        layer.cut(&square(0, 0, 2, 2), w(2, 2), &ShapeFilter::ALL, 0),
        Err(ShapeError::CutDegenerate(holed))
    );
    assert_eq!(layer, before);

    // Invalid cutters are refused.
    let clockwise = Cutter::Convex(vec![v(0, 0), v(0, 2), v(2, 2), v(2, 0)]);
    for cutter in [
        clockwise,
        Cutter::Convex(vec![v(0, 0), v(2, 0)]),
        Cutter::Circle {
            radius: units(2),
            sides: 7,
        },
        Cutter::Circle {
            radius: Fx::ZERO,
            sides: 8,
        },
        square(0, 0, 5000, 1),
    ] {
        assert_eq!(
            layer.cut(&cutter, w(0, 0), &ShapeFilter::ALL, 0),
            Err(ShapeError::InvalidCutter),
            "{cutter:?}"
        );
    }
    // A circle cuts a round hole with one vertex per side.
    let circle = Cutter::Circle {
        radius: units(1),
        sides: 12,
    };
    assert_eq!(
        layer.cut(&circle, w(2, 8), &ShapeFilter::ALL, 0),
        Ok(vec![ShapeChange::Replaced(holed)])
    );
    let ShapeGeometry::Filled { holes, .. } = &layer.get(holed).unwrap().geometry else {
        panic!("not filled");
    };
    assert_eq!(holes.len(), 2);
    assert_eq!(holes[0].len(), 12);

    // Polylines: an open line through the cutter splits in two, the first part keeps the ID and
    // the start ghost, and new ends have none.
    let mut layer = ShapeLayer::new();
    let (open, _) = layer
        .insert(line(
            &[(0, 0), (10, 0)],
            false,
            [Some((-1, -1)), Some((11, -1))],
        ))
        .unwrap();
    let changes = layer
        .cut(&square(-1, -1, 1, 1), w(5, 0), &ShapeFilter::ALL, 0)
        .unwrap();
    assert_eq!(
        changes,
        [ShapeChange::Replaced(open), ShapeChange::Added(ShapeId(2))]
    );
    assert_eq!(
        layer.get(open),
        Some(&line(&[(0, 0), (4, 0)], false, [Some((-1, -1)), None]))
    );
    assert_eq!(
        layer.get(ShapeId(2)),
        Some(&line(&[(6, 0), (10, 0)], false, [None, Some((11, -1))]))
    );

    // A closed loop cut once becomes one open polyline running from the cut's far end, around
    // through the old first vertex, to its near end, under the same ID.
    let (loop_id, _) = layer
        .insert(line(
            &[(20, 0), (30, 0), (30, 10), (20, 10)],
            true,
            [None, None],
        ))
        .unwrap();
    let changes = layer
        .cut(&square(-1, -1, 1, 1), w(25, 10), &ShapeFilter::ALL, 0)
        .unwrap();
    assert_eq!(changes, [ShapeChange::Replaced(loop_id)]);
    assert_eq!(
        layer.get(loop_id),
        Some(&line(
            &[(24, 10), (20, 10), (20, 0), (30, 0), (30, 10), (26, 10)],
            false,
            [None, None]
        ))
    );
}
