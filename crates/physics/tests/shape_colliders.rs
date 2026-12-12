//! Test 13 (shapes and maps contract, fixed rules 2 and 15): shapes map to keyed chains on
//! `STREAM_BODY`, long edges subdivide canonically, and long runs split into pieces.

use physics::keyed::{STREAM_BODY, shape_collider};
use physics::shapes::{ShapeColliderSettings, ShapePolicy, shape_colliders};
use physics::*;
use std::sync::Arc;
use world::shapes::*;

fn w(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn pts(points: &[(i32, i32)]) -> Vec<WorldPos> {
    points.iter().map(|&(x, y)| w(x, y)).collect()
}

const SETTINGS: ShapeColliderSettings = ShapeColliderSettings {
    filter: CollisionFilter { layers: 2, mask: 5 },
    material: Material {
        friction: Fx(9),
        restitution: Fx(1),
    },
};

/// Class 9 has no colliders.
struct Policy;

impl ShapePolicy for Policy {
    fn collider(&self, class: ShapeClass, _: ShapeFlags) -> Option<ShapeColliderSettings> {
        (class != ShapeClass(9)).then_some(SETTINGS)
    }
}

fn line(
    points: &[(i32, i32)],
    closed: bool,
    flags: ShapeFlags,
    ghost: [Option<WorldPos>; 2],
) -> Shape {
    let geometry = WorldGeometry::Polyline {
        points: pts(points),
        closed,
        ghost,
    };
    Shape::from_world(ShapeClass(1), flags, 0, geometry).unwrap()
}

fn chain(def: &ColliderDef) -> &ChainShape {
    match &def.shape {
        ColliderShape::Chain(chain) => chain,
        other => panic!("not a chain: {other:?}"),
    }
}

#[test]
fn shapes_map_to_keyed_chains() {
    let mut layer = ShapeLayer::new();
    let origin = w(-10, 5);
    let (open, _) = layer
        .insert(line(
            &[(0, 0), (10, 0), (10, 10)],
            false,
            ShapeFlags::SOLID,
            [None, None],
        ))
        .unwrap();
    let (looped, _) = layer
        .insert(line(
            &[(20, 0), (30, 0), (25, 8)],
            true,
            ShapeFlags::SOLID,
            [None, None],
        ))
        .unwrap();
    let outer = pts(&[(40, 0), (60, 0), (60, 20), (40, 20)]);
    let hole = pts(&[(45, 5), (45, 10), (50, 5)]);
    let filled = WorldGeometry::Filled {
        outer,
        holes: vec![hole],
    };
    let (solid, _) = layer
        .insert(Shape::from_world(ShapeClass(2), ShapeFlags::SOLID, 0, filled.clone()).unwrap())
        .unwrap();
    let (skipped, _) = layer
        .insert(Shape::from_world(ShapeClass(9), ShapeFlags::SOLID, 0, filled.clone()).unwrap())
        .unwrap();

    // An open polyline: one two-sided open chain at its anchor relative to the origin.
    let colliders = shape_colliders(3, &layer, open, &Policy, origin).unwrap();
    assert_eq!(colliders.len(), 1);
    let (id, def) = &colliders[0];
    assert_eq!(*id, shape_collider(3, open, 0, 0).unwrap());
    assert_eq!(
        (def.body, def.kind, def.filter, def.material),
        (
            STREAM_BODY,
            ColliderKind::Solid,
            SETTINGS.filter,
            SETTINGS.material
        )
    );
    assert_eq!(
        def.local_pose,
        LocalPose {
            offset: v(10, -5),
            rotation: Angle(0)
        }
    );
    let expected = ChainShape {
        points: Arc::from([v(0, 0), v(10, 0), v(10, 10)]),
        closed: false,
        ghost: [None, None],
        sided: Sidedness::Two,
        first_segment: 0,
    };
    assert_eq!(*chain(def), expected);

    // A closed polyline: a loop.
    let colliders = shape_colliders(3, &layer, looped, &Policy, origin).unwrap();
    let loop_chain = chain(&colliders[0].1);
    assert!(loop_chain.closed && loop_chain.sided == Sidedness::Two);
    assert_eq!(loop_chain.points[..], [v(0, 0), v(10, 0), v(5, 8)]);

    // A filled shape: one closed one-sided run per ring, outer counterclockwise and the hole
    // clockwise, so the front (right of each segment) faces out of the solid.
    let colliders = shape_colliders(0, &layer, solid, &Policy, w(0, 0)).unwrap();
    let ids: Vec<_> = colliders.iter().map(|(id, _)| *id).collect();
    assert_eq!(
        ids,
        [
            shape_collider(0, solid, 0, 0).unwrap(),
            shape_collider(0, solid, 1, 0).unwrap()
        ]
    );
    assert_eq!(colliders[0].1.local_pose.offset, v(40, 0));
    let ring = chain(&colliders[0].1);
    assert_eq!(
        (ring.closed, ring.sided, ring.ghost),
        (true, Sidedness::One, [None, None])
    );
    assert_eq!(ring.points[..], [v(0, 0), v(20, 0), v(20, 20), v(0, 20)]);
    assert_eq!(
        chain(&colliders[1].1).points[..],
        [v(5, 5), v(5, 10), v(10, 5)]
    );
    assert!(geom::ring_area2(&chain(&colliders[1].1).points) < 0);

    // The policy's `None` gives no colliders; an unknown shape is an error.
    assert!(
        shape_colliders(0, &layer, skipped, &Policy, w(0, 0))
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        shape_colliders(0, &layer, ShapeId(99), &Policy, w(0, 0)),
        Err(PhysicsError::InvalidValue("unknown shape"))
    );
    assert_eq!(layer.boundary(ShapeId(99)), None);

    // Canonical subdivision: 300 units in 3 parts, exact points, both directions equal.
    let max = MAX_SEGMENT;
    assert_eq!(
        geom::subdivide(v(0, 0), v(300, 0), max).unwrap(),
        [v(100, 0), v(200, 0)]
    );
    assert_eq!(geom::subdivide(v(0, 0), v(128, 0), max).unwrap(), []);
    assert_eq!(
        geom::subdivide(v(0, 0), Vec2Fx::new(Fx(max.raw() + 1), Fx::ZERO), max)
            .unwrap()
            .len(),
        1
    );
    let (a, b) = (
        Vec2Fx::new(Fx(3), Fx(-7)),
        Vec2Fx::new(Fx(19_000_001), Fx(-26_000_003)),
    );
    let forward = geom::subdivide(a, b, max).unwrap();
    let mut backward = geom::subdivide(b, a, max).unwrap();
    backward.reverse();
    assert_eq!(forward, backward);
    let mut all = vec![a];
    all.extend(&forward);
    all.push(b);
    for pair in all.windows(2) {
        let d = pair[1] - pair[0];
        assert!(
            d.x.raw().abs() <= max.raw() && d.y.raw().abs() <= max.raw(),
            "{d:?}"
        );
    }
    // The contract's example: rounding may exceed MAX_SEGMENT in length but never per axis.
    let diagonal = geom::subdivide(
        Vec2Fx::ZERO,
        Vec2Fx::new(Fx(11_863_283), Fx(11_863_283)),
        max,
    )
    .unwrap();
    assert_eq!(diagonal, [Vec2Fx::new(Fx(5_931_641), Fx(5_931_641))]);
    assert_eq!(
        geom::subdivide(a, b, Fx::ZERO),
        Err(geom::GeomError::OutOfRange)
    );
    // The boundary subdivides stored edges and counts segments after subdivision.
    let (long, _) = layer
        .insert(line(
            &[(0, 100), (300, 100), (300, 400)],
            false,
            ShapeFlags::SOLID,
            [None, None],
        ))
        .unwrap();
    let runs = layer.boundary(long).unwrap();
    let expected = [
        v(0, 0),
        v(100, 0),
        v(200, 0),
        v(300, 0),
        v(300, 100),
        v(300, 200),
        v(300, 300),
    ];
    assert_eq!((runs.len(), &runs[0].points[..]), (1, &expected[..]));

    // Runs over MAX_CHAIN_POINTS points split; one-sided pieces take the adjacent subdivided point
    // as their ghost at the split and keep the shape's ghosts at the ends.
    let zigzag: Vec<(i32, i32)> = (0..131)
        .map(|i| (i, if i % 2 == 0 { 0 } else { 4000 }))
        .collect();
    let ghosts = [Some(w(-1, 4000)), Some(w(131, 4000))];
    let one = ShapeFlags::SOLID.union(ShapeFlags::ONE_SIDED);
    let (sided, _) = layer.insert(line(&zigzag, false, one, ghosts)).unwrap();
    let runs = layer.boundary(sided).unwrap();
    let flat: Vec<Vec2Fx> = {
        let mut whole = runs[0].points.to_vec();
        whole.extend(&runs[1].points[1..]);
        whole
    };
    assert_eq!(flat.len(), 130 * 32 + 1);
    let anchor = layer.get(sided).unwrap().anchor;
    let rel = |p: WorldPos| Some(anchor.delta_to(p));
    assert_eq!(runs.len(), 2);
    assert_eq!(
        (runs[0].piece, runs[0].first_segment, runs[0].points.len()),
        (0, 0, MAX_CHAIN_POINTS)
    );
    assert_eq!((runs[1].piece, runs[1].first_segment), (1, 4095));
    assert_eq!(runs[0].ghost, [rel(ghosts[0].unwrap()), Some(flat[4096])]);
    assert_eq!(runs[1].ghost, [Some(flat[4094]), rel(ghosts[1].unwrap())]);
    assert!(
        runs.iter()
            .all(|run| !run.closed && run.sided == Sidedness::One)
    );
    let colliders = shape_colliders(1, &layer, sided, &Policy, w(0, 0)).unwrap();
    assert_eq!(colliders[1].0, shape_collider(1, sided, 0, 1).unwrap());
    assert_eq!(chain(&colliders[1].1).first_segment, 4095);
    // Two-sided pieces get no ghosts.
    let (plain, _) = layer
        .insert(line(&zigzag, false, ShapeFlags::SOLID, [None, None]))
        .unwrap();
    let runs = layer.boundary(plain).unwrap();
    assert_eq!(runs.len(), 2);
    assert!(
        runs.iter()
            .all(|run| run.ghost == [None, None] && run.sided == Sidedness::Two)
    );
}
