//! `NavSource::from_shapes` names its query limits: more than `MAX_REGION_RESULTS` areas in one
//! tile of the region is `TooManyAreas`, and more than that many shapes in one area's bounds is
//! `TooManyBlockers(area)`, never a build error for a made-up shape.

use fixed::{Fx, WorldPos};
use nav::{NavShapeError, NavSource};
use world::WorldAabb;
use world::shapes::{
    MAX_REGION_RESULTS, Shape, ShapeClass, ShapeFlags, ShapeId, ShapeLayer, WorldGeometry,
};

fn w(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn square(flags: ShapeFlags, x: i32, y: i32, side: i32) -> Shape {
    let outer = vec![
        w(x, y),
        w(x + side, y),
        w(x + side, y + side),
        w(x, y + side),
    ];
    let geometry = WorldGeometry::Filled {
        outer,
        holes: vec![],
    };
    Shape::from_world(ShapeClass(1), flags, 0, geometry).unwrap()
}

/// `count` unit squares two units apart in rows of 300, from `(x, y)`.
fn grid(layer: &mut ShapeLayer, flags: ShapeFlags, x: i32, y: i32, count: usize) {
    for i in 0..count as i32 {
        layer
            .insert(square(flags, x + 2 * (i % 300), y + 2 * (i / 300), 1))
            .unwrap();
    }
}

#[test]
fn too_many_areas_or_blockers_are_named() {
    let region = WorldAabb::new(w(-1, -1), w(1000, 1000)).unwrap();
    let limit = MAX_REGION_RESULTS + 1;

    let mut areas = ShapeLayer::new();
    grid(&mut areas, ShapeFlags::NAV_AREA, 0, 0, limit);
    let found = NavSource::from_shapes(&areas, region, w(0, 0), Fx::ZERO);
    assert_eq!(found, Err(NavShapeError::TooManyAreas));

    let mut crowded = ShapeLayer::new();
    let (area, _) = crowded
        .insert(square(ShapeFlags::NAV_AREA, 0, 0, 800))
        .unwrap();
    grid(&mut crowded, ShapeFlags::NAV_BLOCK, 10, 10, limit);
    let found = NavSource::from_shapes(&crowded, region, w(0, 0), Fx::ZERO);
    assert_eq!(found, Err(NavShapeError::TooManyBlockers(area)));
    assert_eq!(area, ShapeId(1));
}
