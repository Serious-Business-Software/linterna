//! Tile rasterization limits: scanline and line work counts against `MAX_TILE_WORK` whether or
//! not it sets tiles, tiles spread one per chunk fail at `MAX_BASE_CHUNKS` chunks before any chunk
//! is allocated, and tile-only areas past the hole and ring point limits are `oversized`.

use fixed::{Fx, WorldPos};
use world::import::*;
use world::shapes::{MAX_HOLES, MAX_RING_POINTS};
use world::{MAX_BASE_CHUNKS, Tile};

/// A planar point in 1e-7 meters.
fn at(x: i64, y: i64) -> GeoCoord {
    GeoCoord {
        lat_e7: y,
        lon_e7: x,
    }
}

const M: i64 = 10_000_000;

fn import(geometry: GeoGeometry, width: i32, upm: i32) -> Result<GeoImport, ImportError> {
    let kind = match geometry {
        GeoGeometry::Line(_) => GeoKind::Line,
        _ => GeoKind::Area,
    };
    let rules = GeoRules {
        rules: vec![GeoRule {
            when: Default::default(),
            kinds: vec![kind],
            shape: None,
            tile: Some((
                Tile {
                    id: 1,
                    solid: true,
                    opaque: false,
                },
                Fx::from_int(width),
            )),
        }],
    };
    let feature = GeoFeature {
        source: GeoSource::Way(1),
        part: 0,
        geometry,
        properties: Default::default(),
    };
    let projection = Projection::Planar {
        origin: at(0, 0),
        world_origin: WorldPos::default(),
        units_per_meter: Fx::from_int(upm),
    };
    build(&[feature], &projection, &rules)
}

fn assert_limit(result: Result<GeoImport, ImportError>, words: &str) {
    let Err(error) = result else {
        panic!("expected the limit")
    };
    assert_eq!(error.context(), "geo tiles");
    assert!(error.message().contains(words), "{}", error.message());
}

#[test]
fn scanline_and_line_work_is_bounded() {
    // A sliver 0.01 m wide and 60 km tall with 402 edges: about 960000 rows at 16 units per meter
    // and no tile centre inside.
    let up = (0..=200).map(|k| at(0, k * 300 * M));
    let down = (0..=200).rev().map(|k| at(M / 100, k * 300 * M));
    let sliver = GeoGeometry::Area {
        outer: up.chain(down).collect(),
        holes: vec![],
    };
    assert_limit(import(sliver, 0, 16), "work");

    // A zero-width zigzag of 300 segments, each crossing about a million rows.
    let zigzag = (0..=300)
        .map(|k| at(k * M / 1000, (k % 2) * 62_000 * M))
        .collect();
    assert_limit(import(GeoGeometry::Line(zigzag), 0, 16), "work");

    // A short version of each is fine.
    let small = (0..=2).map(|k| at(k * M, (k % 2) * M)).collect();
    assert!(import(GeoGeometry::Line(small), 1, 1).is_ok());
}

#[test]
fn tiles_one_per_chunk_stop_at_the_chunk_limit() {
    // Zero width through tile centres every 16 columns and 17 rows: one tile per chunk.
    let steps = MAX_BASE_CHUNKS as i64 + 1;
    let half = M / 2 / 64;
    let line = vec![
        at(half, half),
        at(half + 16 * steps * M / 64, half + 17 * steps * M / 64),
    ];
    assert_limit(import(GeoGeometry::Line(line), 0, 64), "chunks");
}

#[test]
fn tile_only_areas_past_the_ring_limits_are_oversized() {
    let square = |x: i64, y: i64, side: i64| {
        vec![
            at(x * M, y * M),
            at((x + side) * M, y * M),
            at((x + side) * M, (y + side) * M),
            at(x * M, (y + side) * M),
        ]
    };
    let holes = |n: usize| {
        (0..n as i64)
            .map(|i| square(1 + 3 * (i % 40), 1 + 3 * (i / 40), 1))
            .collect::<Vec<_>>()
    };
    let ok = import(
        GeoGeometry::Area {
            outer: square(0, 0, 200),
            holes: holes(MAX_HOLES),
        },
        0,
        1,
    )
    .unwrap();
    assert_eq!(ok.report.matched, [(0, 1)].into());
    let many = import(
        GeoGeometry::Area {
            outer: square(0, 0, 200),
            holes: holes(MAX_HOLES + 1),
        },
        0,
        1,
    )
    .unwrap();
    assert_eq!(many.report.skipped, [("oversized".to_owned(), 1)].into());
    let long: Vec<GeoCoord> = (0..=MAX_RING_POINTS as i64)
        .map(|i| at(i * M / 100, (i % 2) * M))
        .chain([at(0, 5 * M)])
        .collect();
    let points = import(
        GeoGeometry::Area {
            outer: long,
            holes: vec![],
        },
        0,
        1,
    )
    .unwrap();
    assert_eq!(points.report.skipped, [("oversized".to_owned(), 1)].into());
    assert_eq!(MAX_TILE_WORK, 1 << 28);
}
