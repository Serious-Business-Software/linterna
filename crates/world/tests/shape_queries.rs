//! Test 22 (shapes and maps contract, rule 4 and SA-7): point queries include boundaries and
//! exclude holes, regions return every shape whose geometry touches the closed area, filters
//! select by flags and class range, limits are enforced, and every answer is the same on a layer
//! rebuilt from its save and on a layer built over a `ShapeBase`.

use fixed::{Fx, WorldPos};
use std::sync::Arc;
use world::shapes::*;
use world::{ChunkCoord, WorldAabb};

fn w(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn half(x: i32, y: i32) -> WorldPos {
    let h = |v: i32| Fx::from_int(v).add(Fx::ONE.div(Fx::from_int(2)));
    WorldPos::from_units(h(x), h(y))
}

fn filled(class: u16, flags: ShapeFlags, outer: &[(i32, i32)], holes: &[&[(i32, i32)]]) -> Shape {
    let ring = |points: &[(i32, i32)]| points.iter().map(|&(x, y)| w(x, y)).collect::<Vec<_>>();
    let geometry = WorldGeometry::Filled {
        outer: ring(outer),
        holes: holes.iter().map(|hole| ring(hole)).collect(),
    };
    Shape::from_world(ShapeClass(class), flags, 0, geometry).unwrap()
}

fn square(class: u16, flags: ShapeFlags, x0: i32, y0: i32, x1: i32, y1: i32) -> Shape {
    filled(class, flags, &[(x0, y0), (x1, y0), (x1, y1), (x0, y1)], &[])
}

fn line(from: (i32, i32), to: (i32, i32)) -> Shape {
    let geometry = WorldGeometry::Polyline {
        points: vec![w(from.0, from.1), w(to.0, to.1)],
        closed: false,
        ghost: [None, None],
    };
    Shape::from_world(ShapeClass(1), ShapeFlags::SOLID, 0, geometry).unwrap()
}

fn area(min: WorldPos, max: WorldPos) -> WorldAabb {
    WorldAabb::new(min, max).unwrap()
}

fn ids(found: Result<Vec<ShapeId>, ShapeError>) -> Vec<u32> {
    found.unwrap().into_iter().map(|id| id.0).collect()
}

/// Shapes 1 to 5: a holed square, an overlapping opaque square of class 2, a polyline, a far
/// square and a long thin bar.
fn shapes() -> Vec<(ShapeId, Shape)> {
    let solid = ShapeFlags::SOLID;
    let holed = filled(
        1,
        solid,
        &[(0, 0), (10, 0), (10, 10), (0, 10)],
        &[&[(3, 3), (3, 6), (6, 6), (6, 3)]],
    );
    vec![
        (ShapeId(1), holed),
        (
            ShapeId(2),
            square(2, solid.union(ShapeFlags::OPAQUE), 8, 8, 12, 12),
        ),
        (ShapeId(3), line((20, 0), (30, 0))),
        (ShapeId(4), square(1, solid, 30_000, 30_000, 30_003, 30_003)),
        (ShapeId(5), square(1, solid, 0, 500, 4_000, 501)),
    ]
}

fn check(layer: &ShapeLayer, with_line: bool) {
    let all = ShapeFilter::ALL;
    let point = |at: WorldPos, filter: &ShapeFilter| ids(layer.point_query(at, filter));
    assert_eq!(point(w(1, 1), &all), [1]);
    assert_eq!(point(half(4, 4), &all), [] as [u32; 0], "inside the hole");
    assert_eq!(point(w(3, 4), &all), [1], "on the hole's boundary");
    assert_eq!(point(w(0, 5), &all), [1], "on the outer boundary");
    assert_eq!(point(w(9, 9), &all), [1, 2]);
    assert_eq!(point(w(12, 12), &all), [2], "a corner");
    assert_eq!(
        point(w(25, 0), &all),
        [] as [u32; 0],
        "polylines hold no area"
    );
    assert_eq!(point(half(30_001, 30_001), &all), [4]);
    assert_eq!(point(half(3_000, 500), &all), [5]);
    let class_two = ShapeFilter {
        classes: ClassRange { min: 2, max: 2 },
        ..all
    };
    let opaque = ShapeFilter {
        require: ShapeFlags::OPAQUE,
        ..all
    };
    let clear = ShapeFilter {
        exclude: ShapeFlags::OPAQUE,
        ..all
    };
    assert_eq!(point(w(9, 9), &class_two), [2]);
    assert_eq!(point(w(9, 9), &opaque), [2]);
    assert_eq!(point(w(9, 9), &clear), [1]);

    let region = |min: WorldPos, max: WorldPos| ids(layer.region(area(min, max), &all));
    let line_id: &[u32] = if with_line { &[3] } else { &[] };
    assert_eq!(region(w(4, 4), w(5, 5)), [] as [u32; 0], "inside the hole");
    assert_eq!(region(w(4, 4), w(7, 5)), [1], "across the hole's edge");
    assert_eq!(region(w(1, 1), w(2, 2)), [1], "inside the area");
    assert_eq!(region(w(12, 12), w(13, 13)), [2], "touching a corner");
    assert_eq!(
        region(w(30, 0), w(31, 1)),
        line_id,
        "touching a polyline's end"
    );
    assert_eq!(region(w(25, -1), w(26, 1)), line_id, "across a polyline");
    assert_eq!(
        region(w(25, 1), w(26, 2)),
        [] as [u32; 0],
        "beside a polyline"
    );
    let wide = region(w(-5, -5), w(100, 100));
    let expected: Vec<u32> = [1, 2].into_iter().chain(line_id.iter().copied()).collect();
    assert_eq!(wide, expected);
    assert_eq!(region(w(0, 0), w(4_096, 600)).last(), Some(&5));
    assert_eq!(
        layer.region(area(w(0, 0), w(4_097, 1)), &all),
        Err(ShapeError::QueryLimit)
    );
    assert_eq!(ids(layer.region(area(w(0, 0), w(12, 12)), &class_two)), [2]);

    // `shapes_touching` through the index agrees with each shape's own chunks.
    for (min, end) in [
        ((0, 0), (1, 1)),
        ((-1, -1), (2, 2)),
        ((0, 31), (250, 32)),
        ((1_875, 1_875), (1_876, 1_876)),
    ] {
        let chunks = ChunkBounds {
            min: ChunkCoord { x: min.0, y: min.1 },
            end: ChunkCoord { x: end.0, y: end.1 },
        };
        let expected: Vec<ShapeId> = layer
            .iter()
            .map(|(id, _)| id)
            .filter(|&id| {
                let own = layer.chunks(id).unwrap();
                own.min.x < chunks.end.x
                    && chunks.min.x < own.end.x
                    && own.min.y < chunks.end.y
                    && chunks.min.y < own.end.y
            })
            .collect();
        assert_eq!(layer.shapes_touching(chunks), expected, "{min:?}..{end:?}");
        assert!(!expected.is_empty(), "{min:?}..{end:?} touches something");
    }
}

#[test]
fn shape_layer_point_and_region_queries() {
    let mut layer = ShapeLayer::new();
    for (id, shape) in shapes() {
        layer.insert_with_id(id, shape).unwrap();
    }
    check(&layer, true);

    // The same answers from a layer rebuilt from its save.
    let rebuilt = ShapeLayer::from_diff(layer.diff(), None).unwrap();
    check(&rebuilt, true);

    // And from a based layer: shapes 1 to 3 in the base, 4 and 5 in the overlay; removing the
    // base polyline drops it from every answer.
    let base = Arc::new(ShapeBase::new(shapes()[..3].to_vec()).unwrap());
    let mut based = ShapeLayer::with_base(base.clone());
    for (id, shape) in shapes().into_iter().skip(3) {
        based.insert_with_id(id, shape).unwrap();
    }
    check(&based, true);
    based.remove(ShapeId(3)).unwrap();
    check(&based, false);
    check(
        &ShapeLayer::from_diff(based.diff(), Some(base)).unwrap(),
        false,
    );

    // A region may match at most `MAX_REGION_RESULTS` shapes.
    let many: Vec<(ShapeId, Shape)> = (0..=MAX_REGION_RESULTS as i32)
        .map(|i| {
            let (x, y) = ((i % 257) * 15, (i / 257) * 15);
            let shape = filled(1, ShapeFlags::SOLID, &[(x, y), (x + 1, y), (x, y + 1)], &[]);
            (ShapeId(i as u32 + 1), shape)
        })
        .collect();
    let mut crowded = ShapeLayer::with_base(Arc::new(ShapeBase::new(many).unwrap()));
    let everything = area(w(0, 0), w(4_000, 4_000));
    assert_eq!(
        crowded.region(everything, &ShapeFilter::ALL),
        Err(ShapeError::QueryLimit)
    );
    crowded.remove(ShapeId(1)).unwrap();
    let found = crowded.region(everything, &ShapeFilter::ALL).unwrap();
    assert_eq!(found.len(), MAX_REGION_RESULTS);
    assert_eq!(found.first(), Some(&ShapeId(2)));
}
