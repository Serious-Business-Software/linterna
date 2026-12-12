//! Test 48 (shapes and maps contract, fixed rule 9), first half: `GeoRules` from JSON, first-match
//! rules with wildcards and kinds, shape IDs in (rule, feature) order, long straight segments kept
//! whole, points, and every skip reason, on fixtures whose only area over `MAX_SHAPE_EXTENT` is
//! too wide for SB-14 to clip, and rules with no `tile`.

use std::collections::BTreeMap;
use std::sync::Arc;

use fixed::{Fx, WorldPos};
use world::TileBase;
use world::import::*;
use world::shapes::{Shape, ShapeClass, ShapeFlags, ShapeId, ShapeLayer, WorldGeometry};

/// A planar point `x` meters east and `y` north, one unit per meter from the world origin.
fn m(x: i64, y: i64) -> GeoCoord {
    GeoCoord {
        lat_e7: y * 10_000_000,
        lon_e7: x * 10_000_000,
    }
}

fn w(x: i64, y: i64) -> WorldPos {
    let split = |v: i64| ((v >> 10) as i32, Fx::from_int((v & 1023) as i32));
    let ((cx, lx), (cy, ly)) = (split(x), split(y));
    WorldPos {
        chunk: [cx, cy],
        local: [lx, ly],
    }
}

fn feature(id: i64, tags: &[(&str, &str)], geometry: GeoGeometry) -> GeoFeature {
    GeoFeature {
        source: GeoSource::Way(id),
        part: 0,
        geometry,
        properties: tags
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect(),
    }
}

fn line(points: &[(i64, i64)]) -> GeoGeometry {
    GeoGeometry::Line(points.iter().map(|&(x, y)| m(x, y)).collect())
}

fn area(points: &[(i64, i64)]) -> GeoGeometry {
    GeoGeometry::Area {
        outer: points.iter().map(|&(x, y)| m(x, y)).collect(),
        holes: Vec::new(),
    }
}

fn polyline(class: u16, flags: ShapeFlags, data: u32, points: &[(i64, i64)]) -> Shape {
    let points = points.iter().map(|&(x, y)| w(x, y)).collect();
    let geometry = WorldGeometry::Polyline {
        points,
        closed: false,
        ghost: [None, None],
    };
    Shape::from_world(ShapeClass(class), flags, data, geometry).unwrap()
}

#[test]
fn geo_rules_build_shapes() {
    let rules: GeoRules = serde_json::from_str(&format!(
        r#"{{"rules": [
            {{"when": {{"building": "*"}}, "kinds": ["Area"], "shape": [1, {solid}, 7]}},
            {{"when": {{"highway": "residential"}}, "kinds": ["Line"], "shape": [2, 0, 0]}},
            {{"when": {{"highway": "*"}}, "shape": [3, {one}, 9]}},
            {{"when": {{"amenity": "bench"}}, "kinds": ["Point"], "shape": [4, 0, 0]}},
            {{"when": {{"landuse": "*"}}}}
        ]}}"#,
        solid = ShapeFlags::SOLID.0,
        one = ShapeFlags::ONE_SIDED.0,
    ))
    .unwrap();
    assert_eq!(rules.rules[2].kinds, Vec::<GeoKind>::new());
    assert!(serde_json::from_str::<GeoRules>(r#"{"rules": [{"whan": {}}]}"#).is_err());

    let features = vec![
        feature(
            1,
            &[("highway", "primary")],
            line(&[(0, 0), (10, 0), (10, 10)]),
        ),
        feature(
            2,
            &[("building", "yes")],
            area(&[(20, 20), (30, 20), (30, 30), (20, 30)]),
        ),
        // Repeated and collinear points go; the 3000-unit straight run stays one segment.
        feature(
            3,
            &[("highway", "residential")],
            line(&[(0, 5), (0, 5), (5, 5), (10, 5), (3000, 5)]),
        ),
        GeoFeature {
            source: GeoSource::Node(4),
            ..feature(0, &[("amenity", "bench")], GeoGeometry::Point(m(1, 2)))
        },
        feature(
            5,
            &[("building", "yes")],
            area(&[(0, 0), (10, 10), (10, 0), (0, 10)]),
        ),
        feature(
            6,
            &[("building", "yes")],
            area(&[(0, 0), (40_000, 0), (40_000, 10), (0, 10)]),
        ),
        feature(7, &[("highway", "path")], line(&[(0, 0), (200_000, 0)])),
        feature(8, &[("name", "nowhere")], line(&[(0, 0), (1, 0)])),
        feature(9, &[("landuse", "grass")], area(&[(0, 0), (1, 0), (1, 1)])),
        feature(10, &[("highway", "residential")], line(&[(1, 1), (1, 1)])),
        feature(11, &[("building", "yes")], line(&[(0, 0), (1, 0)])),
        feature(
            12,
            &[("highway", "service")],
            line(&[(0, 0), (5, 0), (0, 0)]),
        ),
    ];
    let projection = Projection::Planar {
        origin: m(0, 0),
        world_origin: WorldPos::default(),
        units_per_meter: Fx::ONE,
    };
    let built = build(&features, &projection, &rules).unwrap();
    assert_eq!(build(&features, &projection, &rules).unwrap(), built);

    // Rule 0's building, then rule 1's road, then rule 2's roads in input order.
    let square = WorldGeometry::Filled {
        outer: vec![w(20, 20), w(30, 20), w(30, 30), w(20, 30)],
        holes: Vec::new(),
    };
    let expected = vec![
        (
            ShapeId(1),
            Shape::from_world(ShapeClass(1), ShapeFlags::SOLID, 7, square).unwrap(),
        ),
        (
            ShapeId(2),
            polyline(2, ShapeFlags::default(), 0, &[(0, 5), (3000, 5)]),
        ),
        (
            ShapeId(3),
            polyline(3, ShapeFlags::ONE_SIDED, 9, &[(0, 0), (10, 0), (10, 10)]),
        ),
    ];
    let layer = ShapeLayer::with_base(Arc::new(built.shapes.clone()));
    let got: Vec<(ShapeId, Shape)> = layer.iter().map(|(id, s)| (id, s.clone())).collect();
    assert_eq!(got, expected);
    assert_eq!(
        built.points,
        vec![(GeoSource::Node(4), ShapeClass(4), w(1, 2))]
    );
    assert_eq!(built.tiles, TileBase::new(BTreeMap::new()).unwrap());

    let matched: BTreeMap<u32, u32> = [(0, 1), (1, 1), (2, 1), (3, 1), (4, 1)].into();
    assert_eq!(built.report.matched, matched);
    let skipped: BTreeMap<String, u32> = [
        ("far", 1),
        ("invalid_geometry", 3),
        ("oversized", 1),
        ("unmatched", 2),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v))
    .collect();
    assert_eq!(built.report.skipped, skipped);
}
