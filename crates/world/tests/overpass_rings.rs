//! Test 47 (shapes and maps contract, fixed rule 9): Overpass ways with `out geom` or node
//! references, closed ways as areas or lines by the OSM area tag conventions, and multipolygons
//! assembled from member ways (reversed ones included) into outer rings with their inner rings,
//! with every incomplete piece reported.

use std::collections::BTreeMap;
use world::import::*;

/// A point in tenths of a degree (so every fixture lies inside 90 and 180 degrees): `x` east
/// (longitude), `y` north (latitude).
fn p(x: i64, y: i64) -> GeoCoord {
    GeoCoord {
        lat_e7: y * 1_000_000,
        lon_e7: x * 1_000_000,
    }
}

fn node(id: i64, x: i64, y: i64, tags: &str) -> String {
    format!(r#"{{"type": "node", "id": {id}, "lat": {y}e-1, "lon": {x}e-1, "tags": {tags}}}"#)
}

fn way(id: i64, nodes: &[i64], tags: &str) -> String {
    format!(r#"{{"type": "way", "id": {id}, "nodes": {nodes:?}, "tags": {tags}}}"#)
}

/// A way with `out geom` geometry and no node list.
fn geom_way(id: i64, points: &[(i64, i64)], tags: &str) -> String {
    let geometry: Vec<String> = points
        .iter()
        .map(|(x, y)| format!(r#"{{"lat": {y}e-1, "lon": {x}e-1}}"#))
        .collect();
    format!(
        r#"{{"type": "way", "id": {id}, "geometry": [{}], "tags": {tags}}}"#,
        geometry.join(",")
    )
}

fn relation(id: i64, members: &[(i64, &str)], tags: &str) -> String {
    let members: Vec<String> = members
        .iter()
        .map(|(id, role)| format!(r#"{{"type": "way", "ref": {id}, "role": "{role}"}}"#))
        .collect();
    format!(
        r#"{{"type": "relation", "id": {id}, "members": [{}], "tags": {tags}}}"#,
        members.join(",")
    )
}

fn document(elements: &[String]) -> String {
    format!(
        r#"{{"version": 0.6, "elements": [{}]}}"#,
        elements.join(",")
    )
}

/// A square's corners counterclockwise from its lower left.
fn square(x: i64, y: i64, side: i64) -> Vec<(i64, i64)> {
    vec![(x, y), (x + side, y), (x + side, y + side), (x, y + side)]
}

fn ring(points: &[(i64, i64)]) -> Vec<GeoCoord> {
    points.iter().map(|&(x, y)| p(x, y)).collect()
}

/// A closed way through `points` (with its closing point) as `out geom`.
fn closed_way(id: i64, points: &[(i64, i64)]) -> String {
    let mut all = points.to_vec();
    all.push(points[0]);
    geom_way(id, &all, "{}")
}

#[test]
fn overpass_ways_and_multipolygons_assemble_rings() {
    let road = r#"{"highway": "residential"}"#;
    let mut elements = vec![
        node(1, 0, 0, "{}"),
        node(2, 1, 0, "{}"),
        node(3, 1, 1, "{}"),
        node(4, 5, 5, r#"{"amenity": "bench"}"#),
        // Node references, `out geom`, and a closed way that becomes an area.
        way(10, &[1, 2, 3], road),
        geom_way(11, &[(2, 2), (3, 3)], road),
        way(12, &[1, 2, 3, 1], r#"{"building": "yes"}"#),
        // Closed ways follow the OSM area conventions: a roundabout is a line unless area=yes, a
        // coastline is a line, and a closed way with neither kind of tag is an area.
        way(
            15,
            &[1, 2, 3, 1],
            r#"{"highway": "primary", "junction": "roundabout"}"#,
        ),
        way(
            16,
            &[1, 2, 3, 1],
            r#"{"highway": "pedestrian", "area": "yes"}"#,
        ),
        way(17, &[1, 2, 3, 1], r#"{"natural": "coastline"}"#),
        way(18, &[1, 2, 3, 1], r#"{"name": "plaza"}"#),
        way(19, &[1, 2, 3, 1], r#"{"building": "yes", "area": "no"}"#),
        // A way missing a node, and an untagged way that is only geometry.
        way(13, &[1, 99], road),
        way(14, &[1, 3], "{}"),
    ];
    // Multipolygon 100: outer A (0..100) split over three ways, one reversed; outer B (40..60)
    // nested inside A as its own ring; inner rings inside both (attaches to B, the smaller), inside
    // A only, and outside every outer (orphan); one open outer piece that never closes.
    let a = square(0, 0, 100);
    elements.extend([
        geom_way(20, &[a[0], a[1], a[2]], "{}"),
        geom_way(21, &[a[3], a[2]], "{}"),
        geom_way(22, &[a[3], a[0]], "{}"),
        closed_way(23, &square(40, 40, 20)),
        closed_way(24, &square(45, 45, 2)),
        closed_way(25, &square(10, 10, 5)),
        closed_way(26, &square(200, 200, 5)),
        geom_way(27, &[(300, 300), (301, 300), (301, 301)], "{}"),
        relation(
            100,
            &[
                (22, "outer"),
                (21, "outer"),
                (20, ""),
                (23, "outer"),
                (24, "inner"),
                (25, "inner"),
                (26, "inner"),
                (27, "outer"),
            ],
            r#"{"type": "multipolygon", "natural": "water"}"#,
        ),
        relation(101, &[(10, "")], r#"{"type": "route"}"#),
        relation(
            102,
            &[(10, "outer"), (13, "outer")],
            r#"{"type": "multipolygon"}"#,
        ),
    ]);
    let (features, report) = parse_overpass(&document(&elements)).unwrap();
    let mut shuffled = elements.clone();
    shuffled.reverse();
    shuffled.rotate_left(5);
    assert_eq!(
        parse_overpass(&document(&shuffled)).unwrap(),
        (features.clone(), report.clone())
    );

    let got: Vec<(GeoSource, u32, GeoGeometry)> = features
        .iter()
        .map(|f| (f.source.clone(), f.part, f.geometry.clone()))
        .collect();
    let area = |outer: Vec<(i64, i64)>, holes: Vec<Vec<(i64, i64)>>| GeoGeometry::Area {
        outer: ring(&outer),
        holes: holes.iter().map(|h| ring(h)).collect(),
    };
    let a_ring = vec![a[0], a[1], a[2], a[3]];
    assert_eq!(
        got,
        vec![
            (GeoSource::Node(4), 0, GeoGeometry::Point(p(5, 5))),
            (
                GeoSource::Way(10),
                0,
                GeoGeometry::Line(ring(&[(0, 0), (1, 0), (1, 1)]))
            ),
            (
                GeoSource::Way(11),
                0,
                GeoGeometry::Line(ring(&[(2, 2), (3, 3)]))
            ),
            (
                GeoSource::Way(12),
                0,
                area(vec![(0, 0), (1, 0), (1, 1)], vec![])
            ),
            (
                GeoSource::Way(15),
                0,
                GeoGeometry::Line(ring(&[(0, 0), (1, 0), (1, 1), (0, 0)]))
            ),
            (
                GeoSource::Way(16),
                0,
                area(vec![(0, 0), (1, 0), (1, 1)], vec![])
            ),
            (
                GeoSource::Way(17),
                0,
                GeoGeometry::Line(ring(&[(0, 0), (1, 0), (1, 1), (0, 0)]))
            ),
            (
                GeoSource::Way(18),
                0,
                area(vec![(0, 0), (1, 0), (1, 1)], vec![])
            ),
            (
                GeoSource::Way(19),
                0,
                GeoGeometry::Line(ring(&[(0, 0), (1, 0), (1, 1), (0, 0)]))
            ),
            (
                GeoSource::Relation(100),
                0,
                area(a_ring, vec![square(10, 10, 5)])
            ),
            (
                GeoSource::Relation(100),
                1,
                area(square(40, 40, 20), vec![square(45, 45, 2)])
            ),
        ]
    );
    assert_eq!(features[0].properties["amenity"], "bench");
    assert_eq!(features[9].properties["natural"], "water");
    let skipped: BTreeMap<String, u32> = [
        ("missing_node", 2),
        ("orphan_inner", 1),
        ("unclosed_ring", 1),
        ("unsupported_relation", 1),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v))
    .collect();
    assert_eq!(report.skipped, skipped);

    // A bad coordinate names its element and field; an unknown element type is refused.
    let bad = document(&[node(7, 0, 0, "{}").replace(r#""lat": 0e-1"#, r#""lat": 1e40"#)]);
    let error = parse_overpass(&bad).unwrap_err();
    assert_eq!(error.context(), "overpass node 7");
    assert!(error.message().starts_with("lat and lon"));
    assert!(parse_overpass(&document(&[r#"{"type": "area", "id": 1}"#.to_owned()])).is_err());
}
