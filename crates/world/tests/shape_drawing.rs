//! Test 33 (shapes and maps contract, fixed rule 16 and SA-18): `draw_shapes` is pure and exact.
//! Lists repeat exactly, fill triangles cover each filled shape's area exactly in `i128`, draw
//! IDs follow the shape (`draw_base + 2 * id`, `+ 1`), and an ID reaching `DrawIds::KEYED` draws
//! nothing.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::{DrawIds, DrawItem, DrawList, Rgba, StrokeRing};
use world::WorldAabb;
use world::shapes::*;

fn w(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn filled(outer: &[(i32, i32)], holes: &[&[(i32, i32)]]) -> Shape {
    let ring = |points: &[(i32, i32)]| points.iter().map(|&(x, y)| w(x, y)).collect();
    let geometry = WorldGeometry::Filled {
        outer: ring(outer),
        holes: holes.iter().map(|hole| ring(hole)).collect(),
    };
    Shape::from_world(ShapeClass(1), ShapeFlags::SOLID, 0, geometry).unwrap()
}

fn line(points: &[(i32, i32)], closed: bool) -> Shape {
    let geometry = WorldGeometry::Polyline {
        points: points.iter().map(|&(x, y)| w(x, y)).collect(),
        closed,
        ghost: [None, None],
    };
    Shape::from_world(ShapeClass(2), ShapeFlags(0), 0, geometry).unwrap()
}

const FILL: Rgba = Rgba::new(10, 20, 30, 255);
const STROKE: Rgba = Rgba::new(200, 100, 0, 128);

fn style(base: u32) -> impl Fn(ShapeId, &Shape) -> Option<ShapeStyle> {
    move |id, shape| {
        (id != ShapeId(4)).then_some(ShapeStyle {
            fill: Some(FILL),
            stroke: Some((STROKE, Fx::ONE.div(Fx::from_int(4)))),
            layer: shape.class.0 as i8,
            draw_base: base,
        })
    }
}

fn area2(points: &[Vec2Fx], a: u32, b: u32, c: u32) -> i128 {
    let [a, b, c] = [a, b, c].map(|i| points[i as usize]);
    let raw = |v: Fx| i128::from(v.raw());
    (raw(b.x) - raw(a.x)) * (raw(c.y) - raw(a.y)) - (raw(b.y) - raw(a.y)) * (raw(c.x) - raw(a.x))
}

#[test]
fn shape_drawing_is_pure_and_exact() {
    let mut layer = ShapeLayer::new();
    let holed = filled(
        &[(0, 0), (10, 0), (10, 10), (0, 10)],
        &[
            &[(2, 2), (4, 2), (4, 4), (2, 4)],
            &[(6, 5), (8, 5), (8, 8), (6, 8)],
        ],
    );
    let ell = filled(&[(20, 0), (28, 0), (28, 3), (23, 3), (23, 8), (20, 8)], &[]);
    let (a, _) = layer.insert(holed.clone()).unwrap();
    let (b, _) = layer.insert(ell.clone()).unwrap();
    let (c, _) = layer
        .insert(line(&[(0, 20), (5, 25), (10, 20)], false))
        .unwrap();
    let (d, _) = layer
        .insert(line(&[(30, 20), (34, 20), (34, 24)], true))
        .unwrap();
    let (far, _) = layer
        .insert(filled(&[(500, 0), (510, 0), (510, 10)], &[]))
        .unwrap();
    assert_eq!(
        (a, b, c, d, far),
        (ShapeId(1), ShapeId(2), ShapeId(3), ShapeId(4), ShapeId(5))
    );

    let view = WorldAabb::new(w(-1, -1), w(40, 30)).unwrap();
    let base = 1000;
    let mut first = DrawList::default();
    draw_shapes(&layer, view, &style(base), &mut first).unwrap();
    let mut second = DrawList::default();
    draw_shapes(&layer, view, &style(base), &mut second).unwrap();
    assert_eq!(
        first.items(),
        second.items(),
        "draw lists must repeat exactly"
    );

    // Ascending shape ID, fill then stroke; the styled-out shape (4) and the far shape (5) are
    // absent, and a polyline has no fill.
    let ids: Vec<u32> = first.items().iter().map(|item| item.0).collect();
    assert_eq!(ids, [base + 2, base + 3, base + 4, base + 5, base + 7]);
    assert!(first.items().iter().all(|item| !item.1));

    // Fills cover each filled shape's area exactly: the outer's doubled area minus its holes'.
    for (index, shape) in [(0, &holed), (2, &ell)] {
        let DrawItem::Polygon {
            origin,
            points,
            indices,
            color,
            layer,
        } = &first.items()[index].2
        else {
            panic!("item {index} is not a fill");
        };
        assert_eq!((*origin, *color, *layer), (shape.anchor, FILL, 1));
        let ShapeGeometry::Filled { outer, holes } = &shape.geometry else {
            unreachable!()
        };
        let expected =
            geom::ring_area2(outer) + holes.iter().map(|h| geom::ring_area2(h)).sum::<i128>();
        assert_eq!(indices.len() % 3, 0);
        let mut total = 0;
        for triangle in indices.chunks(3) {
            let doubled = area2(points, triangle[0], triangle[1], triangle[2]);
            assert!(doubled > 0, "triangles wind counterclockwise");
            total += doubled;
        }
        assert_eq!(total, expected);
    }

    // Strokes: one item per shape. A filled shape's holds its outer ring and every hole, all
    // closed; a polyline's holds itself, open or closed.
    let DrawItem::Polyline {
        origin,
        rings,
        width,
        color,
        layer: depth,
    } = &first.items()[1].2
    else {
        panic!("item 1 is not a stroke");
    };
    let ShapeGeometry::Filled { outer, holes } = &holed.geometry else {
        unreachable!()
    };
    let expected: Vec<StrokeRing> = std::iter::once(outer)
        .chain(holes)
        .map(|ring| StrokeRing {
            points: ring.to_vec(),
            closed: true,
        })
        .collect();
    assert_eq!(rings, &expected);
    assert_eq!(rings.len(), 3);
    assert_eq!(
        (*origin, *color, *depth, *width),
        (holed.anchor, STROKE, 1, Fx::ONE.div(Fx::from_int(4)))
    );
    let DrawItem::Polyline {
        rings,
        layer: depth,
        ..
    } = &first.items()[4].2
    else {
        panic!("item 4 is not a stroke");
    };
    assert_eq!(rings.len(), 1);
    assert_eq!(
        (rings[0].points.len(), rings[0].closed, *depth),
        (3, false, 2)
    );

    // A view holding only part of the L still draws all of it; drawing appends, and changes no
    // shape.
    let corner = WorldAabb::new(w(26, 1), w(27, 2)).unwrap();
    let before = layer.clone();
    draw_shapes(&layer, corner, &style(base), &mut second).unwrap();
    assert_eq!(second.items().len(), 7);
    assert_eq!(second.items()[5].0, base + 4);
    assert_eq!(layer, before);

    // An ID reaching `DrawIds::KEYED` is `OutOfRange` and draws nothing at all, even for the
    // shapes before it.
    let top = DrawIds::KEYED - 2 * 3 - 1;
    let mut list = DrawList::default();
    assert_eq!(
        draw_shapes(&layer, view, &style(top), &mut list),
        Err(ShapeError::OutOfRange)
    );
    assert!(list.items().is_empty());
    draw_shapes(&layer, view, &style(top - 1), &mut list).unwrap();
    assert_eq!(list.items().last().unwrap().0, DrawIds::KEYED - 1);
}
