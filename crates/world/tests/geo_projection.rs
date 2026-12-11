//! Test 46 (shapes and maps contract, fixed rule 9): `Projection::Local` and `Projection::Planar`
//! give the hand-computed integers of rule 9, round the origin latitude to the nearest angle step,
//! and skip out-of-range and far points with their reasons.

use fixed::{Fx, WorldPos};
use world::import::{GeoCoord, Projection};

/// The world position `raw` Q16.16 units from the zero origin on each axis.
fn pos(x: i64, y: i64) -> WorldPos {
    let split = |raw: i64| ((raw >> 26) as i32, Fx((raw & ((1 << 26) - 1)) as i32));
    let ((cx, lx), (cy, ly)) = (split(x), split(y));
    WorldPos {
        chunk: [cx, cy],
        local: [lx, ly],
    }
}

fn at(lat_e7: i64, lon_e7: i64) -> GeoCoord {
    GeoCoord { lat_e7, lon_e7 }
}

#[test]
fn projections_match_integer_reference() {
    // An origin latitude whose angle is 614430985.53 steps: it rounds up to 614430986, where the
    // cosine is 40795 raw (614430985 would give 40796).
    let (lat0, lon0) = (515_010_103, -1_000_000);
    let unit = Fx::ONE;
    let local = |upm: Fx, world_origin: WorldPos| Projection::Local {
        origin: at(lat0, lon0),
        world_origin,
        units_per_meter: upm,
    };
    let zero = WorldPos::default();
    let projection = local(unit, zero);

    // y = round_div(dlat * 111319490793 * upm, 10^13), x adds cos / 65536.
    assert_eq!(projection.project(at(lat0, lon0)), Ok(zero));
    let a = at(lat0 + 1_000_000, lon0 + 2_000_000);
    assert_eq!(projection.project(a), Ok(pos(908_255_725, 729_543_415)));
    let b = at(lat0 - 1_000_000, lon0 - 2_000_000);
    let wide = local(Fx::from_int(5).div(Fx::from_int(2)), zero);
    assert_eq!(wide.project(b), Ok(pos(-2_270_639_313, -1_823_858_537)));

    // The world origin shifts every result.
    let shifted = WorldPos {
        chunk: [3, -2],
        local: [Fx::from_int(100), Fx::from_int(5)],
    };
    let moved = local(unit, shifted).project(a).unwrap();
    assert_eq!(
        moved,
        WorldPos {
            chunk: [16, 8],
            local: [Fx(42_394_093), Fx(58_782_455)]
        }
    );

    // Ranges: past 90 or 180 degrees is out_of_range before anything else; more than 100 km on
    // either axis is far, and just inside is kept.
    assert_eq!(
        projection.project(at(900_000_001, lon0)),
        Err("out_of_range")
    );
    assert_eq!(
        projection.project(at(-900_000_001, lon0)),
        Err("out_of_range")
    );
    assert_eq!(
        projection.project(at(lat0, 1_800_000_001)),
        Err("out_of_range")
    );
    assert_eq!(
        projection.project(at(lat0, -1_800_000_001)),
        Err("out_of_range")
    );
    assert_eq!(projection.project(at(900_000_000, lon0)), Err("far"));
    assert_eq!(
        projection.project(at(lat0 + 8_900_000, lon0)),
        Ok(pos(0, 6_492_936_392))
    );
    assert_eq!(projection.project(at(lat0 + 9_000_000, lon0)), Err("far"));
    assert_eq!(projection.project(at(lat0, lon0 + 15_000_000)), Err("far"));

    // Planar subtracts its origin, so grid meters in the millions land near the world origin:
    // 1234.5678 m north and 123.45679 m west, at one unit per meter.
    let planar = Projection::Planar {
        origin: at(57_000_000_000_000, 5_300_000_000_000),
        world_origin: zero,
        units_per_meter: unit,
    };
    let grid = at(57_012_345_678_000, 5_298_765_432_100);
    assert_eq!(planar.project(grid), Ok(pos(-8_090_864, 80_908_635)));
    assert_eq!(
        planar.project(at(58_000_001_000_000, 5_300_000_000_000)),
        Err("far")
    );
    assert_eq!(
        planar.project(at(58_000_000_000_000, 5_300_000_000_000)),
        Ok(pos(0, 100_000 << 16))
    );
}
