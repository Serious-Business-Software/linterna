//! Import hardening (shapes and maps contract, fixed rule 9): Overpass refuses coordinates outside
//! 90 degrees of latitude or 180 of longitude, assembles rings from many ways through an endpoint
//! index (same rings, extreme coordinates without overflow), and both parsers refuse output past
//! `MAX_OUTPUT_PER_INPUT_BYTE` times their input.

use world::import::*;

fn document(elements: &[String]) -> String {
    format!(r#"{{"elements": [{}]}}"#, elements.join(","))
}

fn geom_way(id: i64, points: &[(i64, i64)], tags: &str) -> String {
    let geometry: Vec<String> = points
        .iter()
        .map(|(x, y)| format!(r#"{{"lat": {y}, "lon": {x}}}"#))
        .collect();
    format!(
        r#"{{"type": "way", "id": {id}, "geometry": [{}], "tags": {tags}}}"#,
        geometry.join(",")
    )
}

fn multipolygon(id: i64, members: &[(i64, &str)]) -> String {
    let members: Vec<String> = members
        .iter()
        .map(|(id, role)| format!(r#"{{"type": "way", "ref": {id}, "role": "{role}"}}"#))
        .collect();
    format!(
        r#"{{"type": "relation", "id": {id}, "members": [{}], "tags": {{"type": "multipolygon"}}}}"#,
        members.join(",")
    )
}

#[test]
fn overpass_refuses_coordinates_out_of_range() {
    let node = |lat: &str, lon: &str| {
        format!(r#"{{"type": "node", "id": 1, "lat": {lat}, "lon": {lon}, "tags": {{"a": "b"}}}}"#)
    };
    for (lat, lon) in [
        ("90.0000001", "0"),
        ("-91", "0"),
        ("0", "180.0000001"),
        ("0", "-1e3"),
    ] {
        let error = parse_overpass(&document(&[node(lat, lon)])).unwrap_err();
        assert_eq!(error.context(), "overpass node 1");
        assert!(
            error.message().contains("out of range"),
            "{}",
            error.message()
        );
    }
    assert!(parse_overpass(&document(&[node("90", "-180")])).is_ok());
    let way = geom_way(5, &[(0, 0), (181, 0)], r#"{"highway": "x"}"#);
    assert_eq!(
        parse_overpass(&document(&[way])).unwrap_err().context(),
        "overpass way 5"
    );
}

#[test]
fn overpass_assembles_many_ways_and_extreme_rings() {
    // A ring of 20000 one-segment ways around a square, half of them reversed, with IDs shuffled.
    let n = 20_000i64;
    let corner = |i: i64| {
        let (side, t) = (i / (n / 4), i % (n / 4));
        match side % 4 {
            0 => (t, 0),
            1 => (n / 4, t),
            2 => (n / 4 - t, n / 4),
            _ => (0, n / 4 - t),
        }
    };
    let id = |i: i64| 1 + (i * 7919) % n;
    // Exact decimals: each point in 1e-4 degrees.
    let mut elements: Vec<String> = (0..n)
        .map(|i| {
            let (a, b) = (corner(i), corner(i + 1));
            let points = if i % 2 == 0 { [a, b] } else { [b, a] };
            let geometry: Vec<String> = points
                .iter()
                .map(|(x, y)| format!(r#"{{"lat": {y}e-4, "lon": {x}e-4}}"#))
                .collect();
            format!(
                r#"{{"type": "way", "id": {}, "geometry": [{}]}}"#,
                id(i),
                geometry.join(",")
            )
        })
        .collect();
    let members: Vec<(i64, &str)> = (1..=n).map(|i| (i, "outer")).collect();
    elements.push(multipolygon(1, &members));
    let (features, report) = parse_overpass(&document(&elements)).unwrap();
    assert!(report.skipped.is_empty(), "{report:?}");
    assert_eq!(features.len(), 1);
    let GeoGeometry::Area { outer, holes } = &features[0].geometry else {
        panic!()
    };
    assert_eq!((outer.len(), holes.len()), (n as usize, 0));

    // Rings at the extremes of the coordinate range: products stay exact.
    let big = [(-180, -90), (180, -90), (180, 90), (-180, 90), (-180, -90)];
    let hole = [(-1, -1), (1, -1), (1, 1), (-1, 1), (-1, -1)];
    let elements = [
        geom_way(10, &big, "{}"),
        geom_way(11, &hole, "{}"),
        multipolygon(2, &[(10, "outer"), (11, "inner")]),
    ];
    let (features, report) = parse_overpass(&document(&elements)).unwrap();
    assert!(report.skipped.is_empty(), "{report:?}");
    let GeoGeometry::Area { holes, .. } = &features[0].geometry else {
        panic!()
    };
    assert_eq!(holes.len(), 1);
}

#[test]
fn parsers_refuse_amplified_output() {
    // One closed way of 1000 points around a rectangle, shared by 300 multipolygons.
    let mut points = Vec::new();
    points.extend((0..250).map(|i| (i % 180 - 90, -80)));
    points.extend((0..250).map(|i| (89, i % 160 - 80)));
    points.extend((0..250).map(|i| (89 - i % 180, 80)));
    points.extend((0..250).map(|i| (-90, 80 - i % 160)));
    points.push(points[0]);
    let mut elements = vec![geom_way(1, &points, "{}")];
    elements.extend((0..300).map(|r| {
        multipolygon(100 + r, &[(1, "outer")]).replace(
            r#""type": "multipolygon""#,
            r#""type": "multipolygon", "natural": "water""#,
        )
    }));
    let error = parse_overpass(&document(&elements)).unwrap_err();
    assert_eq!(error.context(), "overpass");
    assert!(
        error.message().contains("16 times the input"),
        "{}",
        error.message()
    );
    // The same way in one relation is fine.
    assert!(parse_overpass(&document(&elements[..2])).is_ok());

    // A GeoJSON feature with 100 KB of properties split into 2000 tiny lines.
    let parts: Vec<String> = (0..2000).map(|i| format!("[[{i},0],[{i},1]]")).collect();
    let big = "x".repeat(100_000);
    let json = format!(
        r#"{{"type": "FeatureCollection", "features": [{{"type": "Feature", "properties": {{"note": "{big}"}},
            "geometry": {{"type": "MultiLineString", "coordinates": [{}]}}}}]}}"#,
        parts.join(",")
    );
    let error = parse_geojson(&json).unwrap_err();
    assert_eq!(error.context(), "geojson");
    let small = json.replacen(&big, "x", 1);
    assert_eq!(parse_geojson(&small).unwrap().0.len(), 2000);
    assert_eq!(MAX_OUTPUT_PER_INPUT_BYTE, 16);
}
