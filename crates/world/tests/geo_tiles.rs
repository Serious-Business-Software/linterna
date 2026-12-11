//! Test 49 (shapes and maps contract, fixed rule 9): tile rules rasterize exactly at tile centres,
//! areas with their boundary included and holes cut out, lines within half their width (closed),
//! later features overwriting earlier ones, into a `TileBase`; the report counts each rule.

use std::collections::BTreeMap;

use fixed::{Fx, WorldPos};
use world::import::*;
use world::{Chunk, Tile, TileBase, TileCoord};

/// A planar point in half meters, one unit per meter.
fn h(x: i64, y: i64) -> GeoCoord {
    GeoCoord {
        lat_e7: y * 5_000_000,
        lon_e7: x * 5_000_000,
    }
}

fn ring(points: &[(i64, i64)]) -> Vec<GeoCoord> {
    points.iter().map(|&(x, y)| h(x, y)).collect()
}

fn feature(id: i64, tag: (&str, &str), geometry: GeoGeometry) -> GeoFeature {
    let properties = [(tag.0.to_owned(), tag.1.to_owned())].into();
    GeoFeature {
        source: GeoSource::Way(id),
        part: 0,
        geometry,
        properties,
    }
}

fn tile(id: u16) -> Tile {
    Tile {
        id,
        solid: id == 1,
        opaque: false,
    }
}

#[test]
fn geo_rules_build_tile_bases() {
    let rule = |key: &str, kind: GeoKind, id: u16, width: i32| GeoRule {
        when: [(key.to_owned(), "*".to_owned())].into(),
        kinds: vec![kind],
        shape: None,
        tile: Some((tile(id), Fx::from_int(width))),
    };
    let rules = GeoRules {
        rules: vec![
            rule("building", GeoKind::Area, 1, 0),
            rule("highway", GeoKind::Line, 2, 2),
            rule("water", GeoKind::Area, 3, 0),
        ],
    };
    // Half-meter coordinates: 1 is a tile edge, odd values are tile centres.
    let features = vec![
        // A triangle whose edges run through tile centres: every tile with i + j <= 3.
        feature(
            1,
            ("building", "yes"),
            GeoGeometry::Area {
                outer: ring(&[(1, 1), (7, 1), (1, 7)]),
                holes: vec![],
            },
        ),
        // A square of 7 by 7 centres with a hole whose boundary runs through centres: only the
        // one centre strictly inside the hole is cut out.
        feature(
            2,
            ("building", "yes"),
            GeoGeometry::Area {
                outer: ring(&[(21, 21), (33, 21), (33, 33), (21, 33)]),
                holes: vec![ring(&[(25, 25), (29, 25), (29, 29), (25, 29)])],
            },
        ),
        // A road 2 units wide along row 0 from x 20.5 to 25.5: rows -1, 0 and 1, plus the two
        // centres exactly 1 unit past its ends.
        feature(
            3,
            ("highway", "path"),
            GeoGeometry::Line(ring(&[(41, 1), (51, 1)])),
        ),
        // A triangle at negative coordinates, across chunk borders: a + b <= 6 from (-21, -21).
        feature(
            5,
            ("building", "yes"),
            GeoGeometry::Area {
                outer: ring(&[(-41, -41), (-29, -41), (-41, -29)]),
                holes: vec![],
            },
        ),
        // A diagonal road, checked against a brute-force distance test below.
        feature(
            6,
            ("highway", "track"),
            GeoGeometry::Line(ring(&[(61, 3), (75, 12)])),
        ),
        // Water applied after the buildings overwrites four of the triangle's tiles.
        feature(
            4,
            ("water", "pond"),
            GeoGeometry::Area {
                outer: ring(&[(1, 1), (3, 1), (3, 3), (1, 3)]),
                holes: vec![],
            },
        ),
    ];
    let projection = Projection::Planar {
        origin: h(0, 0),
        world_origin: WorldPos::default(),
        units_per_meter: Fx::ONE,
    };
    let built = build(&features, &projection, &rules).unwrap();

    let mut expected: BTreeMap<TileCoord, Tile> = BTreeMap::new();
    let mut set = |x: i32, y: i32, id: u16| _ = expected.insert(TileCoord { x, y }, tile(id));
    for i in 0..4 {
        for j in 0..4 - i {
            set(i, j, 1);
        }
    }
    for i in 10..17 {
        for j in 10..17 {
            if (i, j) != (13, 13) {
                set(i, j, 1);
            }
        }
    }
    for x in 20..26 {
        for y in -1..=1 {
            set(x, y, 2);
        }
    }
    set(19, 0, 2);
    set(26, 0, 2);
    for a in 0..7 {
        for b in 0..7 - a {
            set(a - 21, b - 21, 1);
        }
    }
    // Centre (x + 0.5, y + 0.5) within 1 unit of the segment from (30.5, 1.5) to (37.5, 6), in
    // half units: 4 * distance^2 <= 2^2 * 4.
    let (a, b) = ((61i64, 3i64), (75i64, 12i64));
    for x in 25..45 {
        for y in -5..15 {
            let p = (2 * x + 1, 2 * y + 1);
            let (dx, dy, px, py) = (b.0 - a.0, b.1 - a.1, p.0 - a.0, p.1 - a.1);
            let (dot, len2) = (px * dx + py * dy, dx * dx + dy * dy);
            let d2 = |qx: i64, qy: i64| qx * qx + qy * qy;
            let near = if dot <= 0 {
                d2(px, py) <= 4
            } else if dot >= len2 {
                d2(p.0 - b.0, p.1 - b.1) <= 4
            } else {
                (px * dy - py * dx).pow(2) <= 4 * len2
            };
            if near {
                set(x as i32, y as i32, 2);
            }
        }
    }
    for (x, y) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
        set(x, y, 3);
    }
    let mut chunks = BTreeMap::new();
    for (coord, tile) in expected {
        let (chunk, local) = coord.split();
        chunks
            .entry(chunk)
            .or_insert_with(|| Chunk::filled(Tile::EMPTY))
            .set(local, tile);
    }
    assert_eq!(built.tiles, TileBase::new(chunks).unwrap());
    assert_eq!(built.shapes, world::shapes::ShapeBase::new(vec![]).unwrap());
    assert_eq!(built.report.matched, [(0, 3), (1, 2), (2, 1)].into());
    assert!(built.report.skipped.is_empty());
}
