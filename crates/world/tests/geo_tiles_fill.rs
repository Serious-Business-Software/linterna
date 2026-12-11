//! Tile rasterization fill counts against the work budget, rewrites of tiles already set
//! included, so many identical overlapping areas cannot bypass the caps by never growing the
//! number of distinct tiles.

use fixed::{Fx, WorldPos};
use world::Tile;
use world::import::*;

#[test]
fn rewriting_the_same_tiles_counts_against_the_work_budget() {
    // A square of 256 by 256 tiles: 65536 tiles of fill plus 256 rows times 4 edges, 66560 work.
    let side = 256 * 10_000_000;
    let corners = [(0, 0), (side, 0), (side, side), (0, side)];
    let outer: Vec<GeoCoord> = corners
        .iter()
        .map(|&(x, y)| GeoCoord {
            lat_e7: y,
            lon_e7: x,
        })
        .collect();
    let squares = |copies: i64| -> Vec<GeoFeature> {
        (0..copies)
            .map(|id| GeoFeature {
                source: GeoSource::Way(id),
                part: 0,
                geometry: GeoGeometry::Area {
                    outer: outer.clone(),
                    holes: vec![],
                },
                properties: Default::default(),
            })
            .collect()
    };
    let rules = GeoRules {
        rules: vec![GeoRule {
            when: Default::default(),
            kinds: vec![],
            shape: None,
            tile: Some((
                Tile {
                    id: 1,
                    solid: true,
                    opaque: false,
                },
                Fx::ZERO,
            )),
        }],
    };
    let projection = Projection::Planar {
        origin: GeoCoord {
            lat_e7: 0,
            lon_e7: 0,
        },
        world_origin: WorldPos::default(),
        units_per_meter: Fx::ONE,
    };
    let budget = 1 << 20;
    // 15 copies (998400 work) fit; 16 rewrite the same 65536 tiles past the budget.
    assert!(build_with_tile_budget(&squares(15), &projection, &rules, budget).is_ok());
    let Err(error) = build_with_tile_budget(&squares(16), &projection, &rules, budget) else {
        panic!("expected the work limit")
    };
    assert_eq!(error.context(), "geo tiles");
    assert!(error.message().contains("work"), "{}", error.message());

    // `build` uses `MAX_TILE_WORK`.
    let default = build(&squares(16), &projection, &rules).unwrap();
    let explicit = build_with_tile_budget(&squares(16), &projection, &rules, MAX_TILE_WORK);
    assert_eq!(explicit.unwrap(), default);
}
