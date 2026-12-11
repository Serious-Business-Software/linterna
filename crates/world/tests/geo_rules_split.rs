//! Test 48 (shapes and maps contract, fixed rule 9), second half: long lines split into valid
//! pieces at `MAX_SHAPE_EXTENT` and `MAX_RING_POINTS`, a single segment past the extent gets exact
//! intermediate points, a one-sided line carries ghosts across each split and a two-sided one
//! does not, and a closed line too big for one shape splits with ghosts around its seam.

use std::sync::Arc;

use fixed::{Fx, WorldPos};
use world::import::*;
use world::shapes::{MAX_RING_POINTS, Shape, ShapeClass, ShapeFlags, ShapeGeometry, ShapeLayer};

fn m(x: i64, y: i64) -> GeoCoord {
    GeoCoord {
        lat_e7: y * 10_000_000,
        lon_e7: x * 10_000_000,
    }
}

/// A piece's points and ghosts in whole world units.
type Piece = (Vec<(i64, i64)>, [Option<(i64, i64)>; 2]);

/// Every built shape's points and ghosts back in whole world units.
fn pieces(features: &[GeoFeature], flags: ShapeFlags) -> Vec<Piece> {
    let rules = GeoRules {
        rules: vec![GeoRule {
            when: Default::default(),
            kinds: vec![],
            shape: Some((ShapeClass(1), flags, 0)),
            tile: None,
        }],
    };
    let projection = Projection::Planar {
        origin: m(0, 0),
        world_origin: WorldPos::default(),
        units_per_meter: Fx::ONE,
    };
    let built = build(features, &projection, &rules).unwrap();
    assert!(built.report.skipped.is_empty(), "{:?}", built.report);
    let layer = ShapeLayer::with_base(Arc::new(built.shapes));
    let units = |shape: &Shape, p: fixed::Vec2Fx| {
        let a = shape.anchor;
        let axis = |i: usize, v: Fx| {
            i64::from(a.chunk[i]) * 1024 + i64::from((a.local[i] + v).raw() >> 16)
        };
        (axis(0, p.x), axis(1, p.y))
    };
    layer
        .iter()
        .map(|(_, shape)| {
            shape.validate().unwrap();
            let ShapeGeometry::Polyline {
                points,
                closed,
                ghost,
            } = &shape.geometry
            else {
                panic!()
            };
            assert!(!closed);
            (
                points.iter().map(|&p| units(shape, p)).collect(),
                ghost.map(|g| g.map(|p| units(shape, p))),
            )
        })
        .collect()
}

fn line(points: &[(i64, i64)]) -> Vec<GeoFeature> {
    let geometry = GeoGeometry::Line(points.iter().map(|&(x, y)| m(x, y)).collect());
    vec![GeoFeature {
        source: GeoSource::Way(1),
        part: 0,
        geometry,
        properties: Default::default(),
    }]
}

#[test]
fn geo_rules_split_long_lines() {
    let two = ShapeFlags::default();
    let one = ShapeFlags::ONE_SIDED;

    // A two-sided staircase 3000 units a step splits where the extent runs out, with no ghosts.
    let stairs = [(0, 0), (3000, 0), (3000, 3000), (6000, 3000), (6000, 6000)];
    assert_eq!(
        pieces(&line(&stairs), two),
        vec![
            (vec![(0, 0), (3000, 0), (3000, 3000)], [None, None]),
            (vec![(3000, 3000), (6000, 3000), (6000, 6000)], [None, None]),
        ]
    );

    // A single 12000-unit segment gets exact intermediate points at thirds (two-sided), and a
    // 10000-unit one at eighths (one-sided, cut to a third of the extent so a part fits with both
    // ghosts).
    assert_eq!(
        pieces(&line(&[(0, 0), (12_000, 3)]), two),
        vec![
            (vec![(0, 0), (4000, 1)], [None, None]),
            (vec![(4000, 1), (8000, 2)], [None, None]),
            (vec![(8000, 2), (12_000, 3)], [None, None]),
        ]
    );
    let long = pieces(&line(&[(0, 0), (10_000, 0)]), one);
    let xs = [0, 1250, 2500, 3750, 5000, 6250, 7500, 8750, 10_000];
    let expected: Vec<_> = (0..8)
        .map(|k| {
            let ghost = |i: Option<usize>| i.map(|i| (xs[i], 0));
            (
                vec![(xs[k], 0), (xs[k + 1], 0)],
                [
                    ghost(k.checked_sub(1)),
                    ghost(Some(k + 2).filter(|&i| i < 9)),
                ],
            )
        })
        .collect();
    assert_eq!(long, expected);

    // One-sided pieces carry their neighbors' points as ghosts across every split.
    let zigzag: Vec<(i64, i64)> = (0..12).map(|i| (i * 1000, (i % 2) * 1000)).collect();
    let got = pieces(&line(&zigzag), one);
    assert!(got.len() > 1);
    for pair in got.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        assert_eq!(a.0.last(), b.0.first());
        assert_eq!(a.1[1], Some(b.0[1]));
        assert_eq!(b.1[0], Some(a.0[a.0.len() - 2]));
    }
    assert_eq!((got[0].1[0], got[got.len() - 1].1[1]), (None, None));

    // More than MAX_RING_POINTS points split by count.
    let many: Vec<(i64, i64)> = (0..MAX_RING_POINTS as i64 + 10)
        .map(|i| (i % 1000, (i / 1000) * 2 + (i % 2)))
        .collect();
    let got = pieces(&line(&many), two);
    assert_eq!(
        got.iter().map(|p| p.0.len()).collect::<Vec<_>>(),
        vec![MAX_RING_POINTS, 11]
    );

    // A closed one-sided ring too wide for one shape splits as an open line whose end pieces
    // take ghosts around the seam.
    let ring = [(0, 0), (5000, 0), (5000, 100), (0, 100), (0, 0)];
    let got = pieces(&line(&ring), one);
    let (first, last) = (&got[0], &got[got.len() - 1]);
    assert_eq!(first.0[0], (0, 0));
    assert_eq!(first.1[0], Some(last.0[last.0.len() - 2]));
    assert_eq!(last.1[1], Some(first.0[1]));
}
