//! Coverage for SB-14 (shapes and maps contract, fixed rule 9): a ring that repair drops while an
//! oversized area is clipped is counted in the report as `repair_dropped`. A spike pokes one raw
//! unit past the 4096-unit seam, so the sliver beyond it rounds to a line and cleans away.

use fixed::{Fx, WorldPos};
use world::import::*;
use world::shapes::{ShapeClass, ShapeFlags, ShapeLayer};

/// A planar point at `x` and `y` in 1e-7 meters, one unit per meter from the world origin.
fn e7(x: i64, y: i64) -> GeoCoord {
    GeoCoord {
        lat_e7: y,
        lon_e7: x,
    }
}

const M: i64 = 10_000_000;

#[test]
fn clipping_counts_the_rings_repair_drops() {
    // 153e-7 m rounds to one raw unit (153 * 65536 / 1e7 = 1.0027).
    let tip = 4096 * M + 153;
    let outer = [
        (0, 0),
        (4000 * M, 0),
        (4000 * M, 9 * M),
        (tip, 10 * M),
        (4000 * M, 11 * M),
        (4000 * M, 20 * M),
        (0, 20 * M),
    ];
    let feature = GeoFeature {
        source: GeoSource::Way(1),
        part: 0,
        geometry: GeoGeometry::Area {
            outer: outer.iter().map(|&(x, y)| e7(x, y)).collect(),
            holes: Vec::new(),
        },
        properties: [("building".to_owned(), "yes".to_owned())].into(),
    };
    let rules = GeoRules {
        rules: vec![GeoRule {
            when: [("building".to_owned(), "*".to_owned())].into(),
            kinds: Vec::new(),
            shape: Some((ShapeClass(1), ShapeFlags::SOLID, 0)),
            tile: None,
        }],
    };
    let projection = Projection::Planar {
        origin: e7(0, 0),
        world_origin: WorldPos::default(),
        units_per_meter: Fx::ONE,
    };
    let built = build(&[feature], &projection, &rules).unwrap();
    assert_eq!(
        built.report.skipped,
        [("repair_dropped".to_owned(), 1)].into()
    );
    assert_eq!(built.report.matched, [(0, 1)].into());
    let layer = ShapeLayer::with_base(std::sync::Arc::new(built.shapes));
    assert_eq!(layer.iter().count(), 1, "only the piece left of the seam");
}
