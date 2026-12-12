//! Import limits: every emitted part costs a fixed amount plus its text ID against the output
//! cap, so empty parts and huge keys cannot amplify output, and `build` refuses an area with too
//! many holes or too many ring points as `oversized` before validating it.

use fixed::{Fx, WorldPos};
use world::import::*;
use world::shapes::{MAX_HOLES, MAX_RING_POINTS, ShapeClass, ShapeFlags};

fn collection(id: &str, kind: &str, coordinates: &str) -> String {
    format!(
        r#"{{"type": "FeatureCollection", "features": [{{"type": "Feature", "id": {id},
            "properties": {{}}, "geometry": {{"type": "{kind}", "coordinates": [{coordinates}]}}}}]}}"#
    )
}

#[test]
fn parts_and_text_ids_count_against_the_output_cap() {
    // 20000 empty line parts.
    let empty = vec!["[]"; 20_000].join(",");
    let error = parse_geojson(&collection("1", "MultiLineString", &empty)).unwrap_err();
    assert!(
        error.message().contains("times the input"),
        "{}",
        error.message()
    );

    // A 100 KB text ID on 1000 two-point lines.
    let lines = vec!["[[0,0],[0,1]]"; 1000].join(",");
    let key = format!("\"{}\"", "k".repeat(100_000));
    assert!(parse_geojson(&collection(&key, "MultiLineString", &lines)).is_err());
    assert_eq!(
        parse_geojson(&collection("\"k\"", "MultiLineString", &lines))
            .unwrap()
            .0
            .len(),
        1000
    );

    // Tiny points are still fine.
    let points: Vec<String> = (0..20_000)
        .map(|i| format!("[{},{}]", i % 100, i / 100))
        .collect();
    let parsed = parse_geojson(&collection("1", "MultiPoint", &points.join(","))).unwrap();
    assert_eq!(parsed.0.len(), 20_000);
}

#[test]
fn areas_past_the_hole_and_point_limits_are_oversized() {
    let m = |x: i64, y: i64| GeoCoord {
        lat_e7: y * 10_000_000,
        lon_e7: x * 10_000_000,
    };
    let square = |x: i64, y: i64, side: i64| {
        vec![
            m(x, y),
            m(x + side, y),
            m(x + side, y + side),
            m(x, y + side),
        ]
    };
    let area = |outer, holes| GeoFeature {
        source: GeoSource::Way(1),
        part: 0,
        geometry: GeoGeometry::Area { outer, holes },
        properties: Default::default(),
    };
    let holes = |n: usize| {
        (0..n as i64)
            .map(|i| square(1 + 3 * (i % 40), 1 + 3 * (i / 40), 1))
            .collect::<Vec<_>>()
    };
    // A staircase outer ring with more than MAX_RING_POINTS points, no collinear ones.
    let stairs: Vec<GeoCoord> = (0..=MAX_RING_POINTS as i64 / 2)
        .flat_map(|i| [m(i, i), m(i + 1, i)])
        .chain([m(MAX_RING_POINTS as i64 / 2 + 1, 0)])
        .collect();
    let features = vec![
        area(square(0, 0, 200), holes(MAX_HOLES)),
        area(square(0, 0, 200), holes(MAX_HOLES + 1)),
        area(stairs, vec![]),
    ];
    let rules = GeoRules {
        rules: vec![GeoRule {
            when: Default::default(),
            kinds: vec![],
            shape: Some((ShapeClass(1), ShapeFlags::default(), 0)),
            tile: None,
        }],
    };
    let projection = Projection::Planar {
        origin: m(0, 0),
        world_origin: WorldPos::default(),
        units_per_meter: Fx::ONE,
    };
    let built = build(&features, &projection, &rules).unwrap();
    assert_eq!(built.report.matched, [(0, 1)].into());
    assert_eq!(built.report.skipped, [("oversized".to_owned(), 2)].into());
}
