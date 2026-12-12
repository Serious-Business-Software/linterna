//! Test 23 (shapes and maps contract, rule 4 and SA-8): layer rays hit filled boundaries (one
//! sided, facing out of the solid, holes included) and polylines (two-sided unless `ONE_SIDED`),
//! report time zero without a normal from inside a filled shape, include the endpoint, quantize
//! toward the start and break ties by time, shape, ring and segment.

use fixed::{Fx, Vec2Fx, WorldPos};
use world::shapes::*;

fn w(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn ring(points: &[(i32, i32)]) -> Vec<WorldPos> {
    points.iter().map(|&(x, y)| w(x, y)).collect()
}

fn square(class: u16, x0: i32, y0: i32, x1: i32, y1: i32, hole: Option<[i32; 4]>) -> Shape {
    let holes = hole
        .map(|[a, b, c, d]| ring(&[(a, b), (a, d), (c, d), (c, b)]))
        .into_iter()
        .collect();
    let outer = ring(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1)]);
    let geometry = WorldGeometry::Filled { outer, holes };
    Shape::from_world(ShapeClass(class), ShapeFlags::SOLID, 0, geometry).unwrap()
}

fn line(flags: ShapeFlags, points: &[(i32, i32)]) -> Shape {
    let geometry = WorldGeometry::Polyline {
        points: ring(points),
        closed: false,
        ghost: [None, None],
    };
    Shape::from_world(ShapeClass(9), flags, 0, geometry).unwrap()
}

fn hit(
    toi: i32,
    shape: u32,
    ring: u16,
    segment: u32,
    normal: Option<(i32, i32)>,
) -> Option<ShapeHit> {
    Some(ShapeHit {
        toi: Fx(toi),
        shape: ShapeId(shape),
        ring,
        segment,
        normal: normal.map(|(x, y)| v(x, y)),
    })
}

#[test]
fn shape_layer_raycasts() {
    let mut layer = ShapeLayer::new();
    let shapes = [
        // 1: a square; its outer ring runs bottom (0), right (1), top (2), left (3).
        square(1, 0, 0, 10, 10, None),
        // 2 and 3: overlapping squares of different classes with the same left edge.
        square(1, 20, 0, 30, 10, None),
        square(2, 20, -5, 30, 5, None),
        // 4: a square with a hole; the hole runs left (0), top (1), right (2), bottom (3).
        square(1, 40, 0, 60, 20, Some([45, 5, 55, 15])),
        // 5: a two-sided polyline; 6: a one-sided one facing -x.
        line(ShapeFlags::SOLID, &[(70, 0), (70, 10)]),
        line(
            ShapeFlags::SOLID.union(ShapeFlags::ONE_SIDED),
            &[(80, 10), (80, 0)],
        ),
        // 7: a 300-unit polyline, subdivided into three 100-unit segments.
        line(ShapeFlags::SOLID, &[(0, 100), (300, 100)]),
        // 8 and 9: abutting squares of one class, stitched: their shared edge is dropped.
        square(3, 0, 200, 10, 210, None),
        square(3, 10, 200, 20, 210, None),
    ];
    for shape in shapes {
        layer.insert(shape).unwrap();
    }
    let all = ShapeFilter::ALL;
    let ray = |from: (i32, i32), delta: (i32, i32)| {
        layer
            .raycast(w(from.0, from.1), v(delta.0, delta.1), &all)
            .unwrap()
    };

    // From outside into the left edge, and exactly to it: the endpoint counts.
    assert_eq!(ray((-5, 5), (10, 0)), hit(32_768, 1, 0, 3, Some((-1, 0))));
    assert_eq!(ray((-5, 5), (5, 0)), hit(65_536, 1, 0, 3, Some((-1, 0))));
    // A third of the way: quantized toward the start.
    assert_eq!(ray((-5, 5), (15, 0)), hit(21_845, 1, 0, 3, Some((-1, 0))));
    // From inside: time zero, no normal; the outward boundary is passed from behind.
    assert_eq!(ray((5, 5), (10, 0)), hit(0, 1, 0, 0, None));
    // Into the corner (0, 0): both edges meet it at the vertex, the lower segment wins, and the
    // kernel gives the vertex its diagonal normal and the time rounded toward the start.
    let corner = ray((-5, -5), (10, 10)).unwrap();
    assert_eq!(
        (corner.toi, corner.shape, corner.ring, corner.segment),
        (Fx(32_767), ShapeId(1), 0, 0)
    );
    assert_eq!(corner.normal, Some(Vec2Fx::new(Fx(-46_811), Fx(-46_811))));

    // Two shapes at the same time: the lower ID wins, and a class filter picks the other.
    assert_eq!(ray((15, 2), (10, 0)), hit(32_768, 2, 0, 3, Some((-1, 0))));
    let second = ShapeFilter {
        classes: ClassRange { min: 2, max: 2 },
        ..all
    };
    assert_eq!(
        layer.raycast(w(15, 2), v(10, 0), &second).unwrap(),
        hit(32_768, 3, 0, 3, Some((-1, 0)))
    );

    // From inside a hole: the hole's boundary faces into the hole.
    assert_eq!(ray((50, 10), (10, 0)), hit(32_768, 4, 1, 2, Some((-1, 0))));
    // Into the holed square from its solid part: time zero.
    assert_eq!(ray((42, 10), (10, 0)), hit(0, 4, 0, 0, None));

    // A two-sided polyline from both sides; a one-sided one only from its front.
    assert_eq!(ray((75, 5), (-10, 0)), hit(32_768, 5, 0, 0, Some((1, 0))));
    assert_eq!(ray((65, 5), (10, 0)), hit(32_768, 5, 0, 0, Some((-1, 0))));
    assert_eq!(ray((75, 5), (10, 0)), hit(32_768, 6, 0, 0, Some((-1, 0))));
    assert_eq!(ray((85, 5), (-10, 0)), None);

    // Down onto the third part of the subdivided polyline.
    assert_eq!(
        ray((250, 105), (0, -10)),
        hit(32_768, 7, 0, 2, Some((0, 1)))
    );

    // Down onto the stitched seam at x = 10: the lower shape's top edge, with the face normal.
    assert_eq!(ray((10, 215), (0, -10)), hit(32_768, 8, 0, 2, Some((0, 1))));
    // Across the dropped shared edge from outside: the far edge of the second square.
    assert_eq!(ray((25, 205), (-10, 0)), hit(32_768, 9, 0, 1, Some((1, 0))));

    // Nothing there, a filter that admits nothing, and the displacement limit.
    assert_eq!(ray((500, 500), (10, 0)), None);
    let none = ShapeFilter {
        require: ShapeFlags::OPAQUE,
        ..all
    };
    assert_eq!(layer.raycast(w(-5, 5), v(10, 0), &none).unwrap(), None);
    assert_eq!(
        layer.raycast(w(0, 0), v(1_025, 0), &all),
        Err(ShapeError::QueryLimit)
    );
    assert!(
        layer
            .raycast(w(-500, 5), v(1_024, 0), &all)
            .unwrap()
            .is_some()
    );
}
