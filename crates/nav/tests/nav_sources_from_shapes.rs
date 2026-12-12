//! Shapes and maps contract, test 35: `NavSource::from_shapes` gives one source per navigation
//! area, ascending, relative to the origin, with the area's holes and its blockers as holes.
//! Abutting blockers, a T-junction included, merge into one hole by shared-edge cancellation, and
//! a courtyard that blockers ring off is filled and counted, and blockers inside another blocker
//! or a courtyard are dropped and counted. Straddling, vertex-touching and overlapping blockers,
//! and blockers on, around or enclosing the area's parts, are `Overlap` naming the shapes; radius
//! failures are `Build`, and far coordinates are `Build(_, OutOfRange)`.
use fixed::{Fx, Vec2Fx, WorldPos};
use nav::{NavArea, NavError, NavLimits, NavShapeError, NavSource, point_in_polygon};
use world::WorldAabb;
use world::shapes::{Shape, ShapeClass, ShapeFlags, ShapeId, ShapeLayer, WorldGeometry};

fn w(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn p(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn rect(x0: i32, y0: i32, x1: i32, y1: i32) -> Vec<WorldPos> {
    vec![w(x0, y0), w(x1, y0), w(x1, y1), w(x0, y1)]
}

fn filled(flags: ShapeFlags, outer: Vec<WorldPos>, holes: Vec<Vec<WorldPos>>) -> Shape {
    let geometry = WorldGeometry::Filled { outer, holes };
    Shape::from_world(ShapeClass(1), flags, 0, geometry).unwrap()
}

/// The area every scene uses: a 40 by 40 square at the origin with a hole at (30, 30)..(36, 36).
fn area() -> Shape {
    let flags = ShapeFlags::NAV_AREA;
    filled(flags, rect(0, 0, 40, 40), vec![rect(30, 30, 36, 36)])
}

fn block(x0: i32, y0: i32, x1: i32, y1: i32) -> Shape {
    filled(ShapeFlags::NAV_BLOCK, rect(x0, y0, x1, y1), vec![])
}

/// A layer of the area (ID 1) and then `others`, IDs ascending from 2.
fn layer(others: Vec<Shape>) -> ShapeLayer {
    let mut layer = ShapeLayer::new();
    for shape in std::iter::once(area()).chain(others) {
        layer.insert(shape).unwrap();
    }
    layer
}

fn region() -> WorldAabb {
    WorldAabb::new(w(-1, -1), w(80, 50)).unwrap()
}

fn sources(layer: &ShapeLayer, radius: i32) -> Result<Vec<NavArea>, NavShapeError> {
    NavSource::from_shapes(layer, region(), w(0, 0), Fx::from_int(radius))
}

/// The ring a counterclockwise blocker or area outline is stored as.
fn ccw(x0: i32, y0: i32, x1: i32, y1: i32) -> Vec<Vec2Fx> {
    vec![p(x0, y0), p(x1, y0), p(x1, y1), p(x0, y1)]
}

/// The area's own hole as stored: clockwise from its smallest vertex.
fn own_hole() -> Vec<Vec2Fx> {
    vec![p(30, 30), p(30, 36), p(36, 36), p(36, 30)]
}

fn overlap(first: u32, second: Option<u32>) -> Result<Vec<NavArea>, NavShapeError> {
    Err(NavShapeError::Overlap {
        area: ShapeId(1),
        first: ShapeId(first),
        second: second.map(ShapeId),
    })
}

#[test]
fn nav_sources_from_shapes() {
    // One source per area, ascending. Holes are the area's own, then its blockers in ID order;
    // a polyline, a shape that only blocks nothing, a blocker in the area's hole and one outside
    // the area are not holes.
    let solid = filled(ShapeFlags::SOLID, rect(20, 4, 26, 8), vec![]);
    let line = WorldGeometry::Polyline {
        points: vec![w(2, 2), w(8, 2)],
        closed: false,
        ghost: [None, None],
    };
    let line = Shape::from_world(ShapeClass(1), ShapeFlags(0), 0, line).unwrap();
    let plain = filled(ShapeFlags(0), rect(2, 20, 6, 24), vec![]);
    let second = filled(ShapeFlags::NAV_AREA, rect(50, 0, 70, 20), vec![]);
    let scene = layer(vec![
        block(10, 10, 16, 16),
        solid,
        line,
        plain,
        block(31, 31, 33, 33),
        block(45, 30, 48, 33),
        second,
    ]);
    let found = sources(&scene, 0).unwrap();
    let holes = vec![own_hole(), ccw(10, 10, 16, 16), ccw(20, 4, 26, 8)];
    let first = NavSource::new(&ccw(0, 0, 40, 40), &holes);
    let other = NavSource::new(&ccw(50, 0, 70, 20), &[]);
    let area = |id, source| NavArea {
        area: ShapeId(id),
        source,
        filled: 0,
        dropped: 0,
    };
    assert_eq!(found, vec![area(1, first.clone()), area(8, other)]);

    // A path across the area goes around the blocker in its way.
    let mesh = first.build(&[]).unwrap();
    let limits = NavLimits { max_nodes: 256 };
    let path = mesh.find_path(p(5, 13), p(20, 13), limits).unwrap();
    assert!(path.complete && path.points.len() > 2, "{path:?}");
    let blocker = ccw(10, 10, 16, 16);
    let strictly_in = |q: &Vec2Fx| {
        let edges =
            (0..4).any(|i| nav::geom::point_on_segment(blocker[i], blocker[(i + 1) % 4], *q));
        point_in_polygon(&blocker, *q) && !edges
    };
    assert!(!path.points.iter().any(strictly_in), "{path:?}");

    // Relative to another origin, and over a region past the query side limit, nothing else changes.
    let moved = NavSource::from_shapes(&scene, region(), w(10, -5), Fx::ZERO).unwrap();
    let shift = |r: &Vec<Vec2Fx>| {
        r.iter()
            .map(|q| Vec2Fx::new(q.x.sub(Fx::from_int(10)), q.y.add(Fx::from_int(5))))
            .collect::<Vec<_>>()
    };
    assert_eq!(moved[0].source.outer, shift(&first.outer));
    assert_eq!(
        moved[0].source.holes,
        first.holes.iter().map(shift).collect::<Vec<_>>()
    );
    let wide = WorldAabb::new(w(-5000, -5000), w(5000, 5000)).unwrap();
    let all = NavSource::from_shapes(&scene, wide, w(0, 0), Fx::ZERO).unwrap();
    assert_eq!(all, found);
    // A region touching only the second area returns only it.
    let east = WorldAabb::new(w(60, 10), w(90, 40)).unwrap();
    let only = NavSource::from_shapes(&scene, east, w(0, 0), Fx::ZERO).unwrap();
    assert_eq!(
        only.iter().map(|s| s.area).collect::<Vec<_>>(),
        vec![ShapeId(8)]
    );

    // Abutting blockers become one hole by shared-edge cancellation.
    let abutting = layer(vec![block(10, 10, 16, 16), block(16, 10, 22, 16)]);
    let merged = sources(&abutting, 0).unwrap();
    assert_eq!(
        merged[0].source.holes,
        vec![own_hole(), ccw(10, 10, 22, 16)]
    );
    // So do blockers in a T-junction: a small one against the middle of a larger one's side.
    let t_junction = layer(vec![block(10, 10, 16, 16), block(16, 12, 20, 14)]);
    let t_outline = vec![
        p(10, 10),
        p(16, 10),
        p(16, 12),
        p(20, 12),
        p(20, 14),
        p(16, 14),
        p(16, 16),
        p(10, 16),
    ];
    assert_eq!(
        sources(&t_junction, 0).unwrap()[0].source.holes,
        vec![own_hole(), t_outline]
    );

    // Blockers that cannot be holes are refused, naming the area and the first offending pair.
    let straddling = layer(vec![block(2, 2, 4, 4), block(35, -5, 45, 5)]);
    assert_eq!(sources(&straddling, 0), overlap(3, None));
    let on_own_hole = layer(vec![block(28, 28, 32, 32)]);
    assert_eq!(sources(&on_own_hole, 0), overlap(2, None));
    let around_own_hole = layer(vec![block(28, 28, 38, 38)]);
    assert_eq!(sources(&around_own_hole, 0), overlap(2, None));
    let enclosing_area = layer(vec![block(-5, -5, 45, 45)]);
    assert_eq!(sources(&enclosing_area, 0), overlap(2, None));
    let corner = layer(vec![block(10, 10, 16, 16), block(16, 16, 20, 20)]);
    assert_eq!(sources(&corner, 0), overlap(2, Some(3)));
    let crossing = layer(vec![
        block(2, 2, 4, 4),
        block(10, 10, 16, 16),
        block(14, 14, 20, 20),
    ]);
    assert_eq!(sources(&crossing, 0), overlap(3, Some(4)));
    // Eight blockers ringing a courtyard become one hole, their outline: the courtyard is filled
    // and counted, and a shed standing in it is covered.
    let mut ring: Vec<Shape> = (0..9)
        .filter(|&i| i != 4)
        .map(|i| {
            let (x, y) = (5 + 4 * (i % 3), 5 + 4 * (i / 3));
            block(x, y, x + 4, y + 4)
        })
        .collect();
    ring.push(block(10, 10, 12, 12));
    let yard = &sources(&layer(ring), 0).unwrap()[0];
    assert_eq!(yard.source.holes, vec![own_hole(), ccw(5, 5, 17, 17)]);
    assert_eq!((yard.filled, yard.dropped), (1, 1));

    // A blocker wholly inside another's solid (a building part in its building) blocks nothing
    // more: it is dropped and counted, as is one inside that one.
    let parts = layer(vec![
        block(5, 5, 25, 25),
        block(10, 10, 14, 14),
        block(11, 11, 12, 12),
    ]);
    let building = &sources(&parts, 0).unwrap()[0];
    assert_eq!(building.source.holes, vec![own_hole(), ccw(5, 5, 25, 25)]);
    assert_eq!((building.filled, building.dropped), (0, 2));

    // The radius is applied after the check, and its failures are the area's build errors.
    let one = layer(vec![block(10, 10, 16, 16)]);
    assert!(sources(&one, 1).is_ok());
    let expected = NavSource::new(&ccw(0, 0, 40, 40), &[own_hole(), ccw(10, 10, 16, 16)]);
    let too_big = expected
        .clone()
        .with_radius(Fx::from_int(30))
        .build(&[])
        .unwrap_err();
    assert_eq!(
        sources(&one, 30),
        Err(NavShapeError::Build(ShapeId(1), too_big))
    );
    let close = layer(vec![block(10, 10, 16, 16), block(18, 10, 24, 16)]);
    assert!(sources(&close, 0).is_ok());
    assert!(matches!(
        sources(&close, 2),
        Err(NavShapeError::Build(ShapeId(1), _))
    ));

    // Points that do not fit Q16.16 relative to the origin are out of range.
    // A 1024-unit chunk 40 chunks east: 40,960 units from the area.
    let east = WorldPos {
        chunk: [40, 0],
        local: [Fx::ZERO; 2],
    };
    let far = NavSource::from_shapes(&one, region(), east, Fx::ZERO);
    assert_eq!(
        far,
        Err(NavShapeError::Build(ShapeId(1), NavError::OutOfRange))
    );
}
