//! Test 45 (shapes and maps contract, fixed rule 9): GeoJSON coordinates parse exactly from their
//! raw number text, properties become strings, and features come out in one canonical order
//! whatever order the file lists them in.

use std::collections::BTreeMap;
use world::import::*;

fn at(lat_e7: i64, lon_e7: i64) -> GeoCoord {
    GeoCoord { lat_e7, lon_e7 }
}

fn collection(features: &[String]) -> String {
    format!(
        r#"{{"type": "FeatureCollection", "features": [{}]}}"#,
        features.join(",")
    )
}

fn point(id: &str, lon: &str, lat: &str, props: &str) -> String {
    let id = match id {
        "" => String::new(),
        id => format!(r#""id": {id},"#),
    };
    format!(
        r#"{{"type": "Feature", {id} "geometry": {{"type": "Point", "coordinates": [{lon}, {lat}]}}, "properties": {props}}}"#
    )
}

fn parse(features: &[String]) -> (Vec<GeoFeature>, ImportReport) {
    parse_geojson(&collection(features)).unwrap()
}

#[test]
fn geojson_numbers_parse_exactly_and_order_by_key() {
    // Raw numbers: more than seven digits, exponents, negative zero, no range check.
    let (features, _) = parse(&[
        point("1", "-0.123456789", "51.50721785", "{}"),
        point("2", "1.5e2", "-3E-4", "{}"),
        point("3", "-0", "-0.0", "{}"),
        point("4", "-181.25", "95", "{}"),
        point("5", "6543210.25", "1e-30", "{}"),
    ]);
    let points: Vec<GeoGeometry> = features.into_iter().map(|f| f.geometry).collect();
    assert_eq!(
        points,
        [
            at(515_072_178, -1_234_568),
            at(-3_000, 1_500_000_000),
            at(0, 0),
            at(950_000_000, -1_812_500_000),
            at(0, 65_432_102_500_000),
        ]
        .map(GeoGeometry::Point)
    );

    // Overflow and exponents past 30 are errors naming the feature and field.
    for (lon, lat) in [("922337203685.4775808", "0"), ("0", "1e31"), ("0", "1e-31")] {
        let error = parse_geojson(&collection(&[point("1", lon, lat, "{}")])).unwrap_err();
        assert_eq!(
            (error.context(), error.message().starts_with("geometry")),
            ("geojson feature 0", true)
        );
    }
    let bad_property = collection(&[
        r#"{"type": "Feature", "geometry": null, "properties": {"a": nul}}"#.to_owned(),
    ]);
    assert!(parse_geojson(&bad_property).is_err());
    assert!(parse_geojson(r#"{"type": "Feature", "features": []}"#).is_err());

    // Property values become strings; raw text keeps its digits and drops whitespace outside strings.
    let props = r#"{"name": "Main St", "lanes": 2, "width": 7.50, "big": 1E3, "oneway": true, "bridge": false,
        "layer": null, "list": [1, "a b", {"k": " v "}], "note": "say \"hi\"", "obj": { "x" : [ ] } }"#;
    let (features, _) = parse(&[point("1", "0", "0", props)]);
    let expected: BTreeMap<String, String> = [
        ("name", "Main St"),
        ("lanes", "2"),
        ("width", "7.50"),
        ("big", "1E3"),
        ("oneway", "true"),
        ("bridge", "false"),
        ("layer", "null"),
        ("list", r#"[1,"a b",{"k":" v "}]"#),
        ("note", r#"say "hi""#),
        ("obj", r#"{"x":[]}"#),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v.to_owned()))
    .collect();
    assert_eq!(features[0].properties, expected);

    // Order: integer IDs ascending, then text IDs (other numbers as raw text), then no ID; ties by
    // canonical geometry, then properties. Shuffling the file changes nothing.
    let listed = vec![
        point("", "2", "0", "{}"),
        point(r#""b""#, "0", "0", "{}"),
        point("7", "0", "0", r#"{"k": "2"}"#),
        point("99999999999999999999", "0", "0", "{}"),
        point("-5", "0", "0", "{}"),
        point("7", "0", "0", r#"{"k": "1"}"#),
        point("1.5", "0", "0", "{}"),
        point("", "1", "0", "{}"),
        point("7", "-1", "0", "{}"),
        point(r#""B""#, "0", "0", "{}"),
        point("1e2", "0", "0", "{}"),
    ];
    let (first, report) = parse(&listed);
    let mut shuffled = listed.clone();
    shuffled.reverse();
    shuffled.rotate_left(4);
    assert_eq!(parse(&shuffled).0, first);
    assert_eq!(report, ImportReport::default());
    let text = |t: &str| GeoSource::Feature(Some(GeoKey::Text(t.to_owned())));
    let int = |i: i64| GeoSource::Feature(Some(GeoKey::Int(i)));
    let order: Vec<(GeoSource, GeoGeometry, Option<String>)> = first
        .into_iter()
        .map(|f| (f.source, f.geometry, f.properties.get("k").cloned()))
        .collect();
    let p = |lon: i64| GeoGeometry::Point(at(0, lon * 10_000_000));
    assert_eq!(
        order,
        vec![
            (int(-5), p(0), None),
            (int(7), p(-1), None),
            (int(7), p(0), Some("1".to_owned())),
            (int(7), p(0), Some("2".to_owned())),
            (text("1.5"), p(0), None),
            (text("1e2"), p(0), None),
            (text("99999999999999999999"), p(0), None),
            (text("B"), p(0), None),
            (text("b"), p(0), None),
            (GeoSource::Feature(None), p(1), None),
            (GeoSource::Feature(None), p(2), None),
        ]
    );

    // Rings drop their closing point; multipolygon parts are numbered by their smallest vertex;
    // features without geometry or with a geometry collection are skipped and counted.
    let square = |x: i32| {
        format!(
            "[[[{x}, 0], [{}, 0], [{}, 1], [{x}, 1], [{x}, 0]]]",
            x + 1,
            x + 1
        )
    };
    let multi = format!(
        r#"{{"type": "Feature", "id": 1, "geometry": {{"type": "MultiPolygon", "coordinates": [{}, {}]}}, "properties": {{}}}}"#,
        square(5),
        square(-3)
    );
    let lines = r#"{"type": "Feature", "id": 2, "geometry": {"type": "MultiLineString", "coordinates": [[[9, 9], [8, 8]], [[1, 1], [2, 2]]]}}"#;
    let empty = r#"{"type": "Feature", "geometry": null, "properties": {"a": 1}}"#;
    let collected =
        r#"{"type": "Feature", "geometry": {"type": "GeometryCollection", "geometries": []}}"#;
    let (features, report) = parse(&[
        multi,
        lines.to_owned(),
        empty.to_owned(),
        collected.to_owned(),
    ]);
    let e7 = |x: i64, y: i64| at(y * 10_000_000, x * 10_000_000);
    let ring = |x: i64| vec![e7(x, 0), e7(x + 1, 0), e7(x + 1, 1), e7(x, 1)];
    let parts: Vec<(u32, GeoGeometry)> =
        features.into_iter().map(|f| (f.part, f.geometry)).collect();
    assert_eq!(
        parts,
        vec![
            (
                0,
                GeoGeometry::Area {
                    outer: ring(-3),
                    holes: vec![]
                }
            ),
            (
                1,
                GeoGeometry::Area {
                    outer: ring(5),
                    holes: vec![]
                }
            ),
            (0, GeoGeometry::Line(vec![e7(1, 1), e7(2, 2)])),
            (1, GeoGeometry::Line(vec![e7(9, 9), e7(8, 8)])),
        ]
    );
    let skipped: BTreeMap<String, u32> = [
        ("no_geometry".to_owned(), 1),
        ("unsupported_geometry".to_owned(), 1),
    ]
    .into();
    assert_eq!(report.skipped, skipped);
}
