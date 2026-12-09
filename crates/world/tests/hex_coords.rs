use std::collections::BTreeSet;

use fixed::{Fx, StateHash};
use game::StateHasher;
use world::{Hex, HexGrid, HexOffset, HexOrientation, TileCoord};

fn hex(q: i32, r: i32) -> Hex {
    Hex::new(q, r)
}

fn at(x: i32, y: i32) -> TileCoord {
    TileCoord { x, y }
}

fn grid(orientation: HexOrientation, offset: HexOffset) -> HexGrid {
    HexGrid::new(orientation, offset, Fx::from_int(28), Fx::from_int(32))
}

const LAYOUTS: [(HexOrientation, HexOffset); 4] = [
    (HexOrientation::PointyTop, HexOffset::Odd),
    (HexOrientation::PointyTop, HexOffset::Even),
    (HexOrientation::FlatTop, HexOffset::Odd),
    (HexOrientation::FlatTop, HexOffset::Even),
];

#[test]
fn cube_coordinates_and_distance() {
    assert_eq!(hex(3, -1).s(), -2);
    assert_eq!(hex(0, 0).distance(hex(3, -1)), 3);
    assert_eq!(hex(-2, 3).distance(hex(2, -1)), 4);
    assert_eq!(hex(1, 1).distance(hex(1, 1)), 0);
    assert_eq!(hex(-4, 0).distance(hex(0, 2)), 6);
    assert_eq!(hex(i32::MIN, 0).distance(hex(i32::MAX, 0)), u32::MAX);
}

#[test]
fn neighbours_go_counter_clockwise_from_plus_q() {
    let around = hex(2, -1).neighbors();
    assert_eq!(
        around,
        [
            hex(3, -1),
            hex(3, -2),
            hex(2, -2),
            hex(1, -1),
            hex(1, 0),
            hex(2, 0)
        ]
    );
    for (i, n) in around.iter().enumerate() {
        assert_eq!(hex(2, -1).neighbor(i), *n);
        assert_eq!(hex(2, -1).neighbor(i + 6), *n);
        assert_eq!(n.distance(hex(2, -1)), 1);
    }
}

#[test]
fn rings_and_areas_hold_the_right_cells() {
    let center = hex(1, -2);
    assert_eq!(center.ring(0), vec![center]);
    for radius in 1..5u32 {
        let ring = center.ring(radius);
        assert_eq!(ring.len(), 6 * radius as usize);
        assert!(ring.iter().all(|h| h.distance(center) == radius));
        assert_eq!(ring.iter().collect::<BTreeSet<_>>().len(), ring.len());
        assert_eq!(ring[0], hex(1 - radius as i32, -2 + radius as i32));
        assert_eq!(ring[1], ring[0].neighbor(0));
    }
    let area = center.within(2);
    assert_eq!(area.len(), 19);
    assert!(area.iter().all(|h| h.distance(center) <= 2));
    assert!(area.windows(2).all(|w| w[0] < w[1]));
    assert_eq!(center.within(0), vec![center]);
}

#[test]
fn offset_coordinates_match_the_four_layouts() {
    let pointy_odd = grid(HexOrientation::PointyTop, HexOffset::Odd);
    assert_eq!(pointy_odd.to_offset(hex(0, 1)), at(0, 1));
    assert_eq!(pointy_odd.to_offset(hex(-1, 3)), at(0, 3));
    assert_eq!(pointy_odd.to_offset(hex(-1, -1)), at(-2, -1));
    let pointy_even = grid(HexOrientation::PointyTop, HexOffset::Even);
    assert_eq!(pointy_even.to_offset(hex(0, 1)), at(1, 1));
    assert_eq!(pointy_even.to_offset(hex(0, -1)), at(0, -1));
    let flat_odd = grid(HexOrientation::FlatTop, HexOffset::Odd);
    assert_eq!(flat_odd.to_offset(hex(3, -1)), at(3, 0));
    assert_eq!(flat_odd.to_offset(hex(1, 0)), at(1, 0));
    let flat_even = grid(HexOrientation::FlatTop, HexOffset::Even);
    assert_eq!(flat_even.to_offset(hex(1, 0)), at(1, 1));
    assert_eq!(flat_even.to_offset(hex(-1, 0)), at(-1, 0));
}

#[test]
fn offset_conversion_round_trips_in_every_layout() {
    for (orientation, offset) in LAYOUTS {
        let grid = grid(orientation, offset);
        for y in -5..6 {
            for x in -5..6 {
                assert_eq!(grid.to_offset(grid.from_offset(at(x, y))), at(x, y));
                assert_eq!(grid.from_offset(grid.to_offset(hex(x, y))), hex(x, y));
            }
        }
    }
}

#[test]
fn an_odd_row_has_the_offset_neighbours_tiled_draws() {
    let grid = grid(HexOrientation::PointyTop, HexOffset::Odd);
    let stored = |row: TileCoord| -> BTreeSet<TileCoord> {
        let hex = grid.from_offset(row);
        hex.neighbors()
            .map(|n| grid.to_offset(n))
            .into_iter()
            .collect()
    };
    let odd: BTreeSet<_> = [at(1, 1), at(1, 0), at(0, 0), at(-1, 1), at(0, 2), at(1, 2)].into();
    assert_eq!(stored(at(0, 1)), odd);
    let even: BTreeSet<_> = [
        at(1, 2),
        at(0, 1),
        at(-1, 1),
        at(-1, 2),
        at(-1, 3),
        at(0, 3),
    ]
    .into();
    assert_eq!(stored(at(0, 2)), even);
}

#[test]
fn grid_sizes_default_to_the_regular_shape() {
    let pointy = grid(HexOrientation::PointyTop, HexOffset::Odd);
    assert_eq!(
        (pointy.width(), pointy.height()),
        (Fx::from_int(28), Fx::from_int(32))
    );
    assert_eq!(pointy.side(), Fx::from_int(16));
    let flat = grid(HexOrientation::FlatTop, HexOffset::Even);
    assert_eq!(flat.side(), Fx::from_int(14));
    assert_eq!(flat.orientation(), HexOrientation::FlatTop);
    assert_eq!(flat.offset(), HexOffset::Even);
    assert_eq!(pointy.with_side(Fx::from_int(10)).side(), Fx::from_int(10));
    assert_eq!(pointy.with_side(Fx::from_int(99)).side(), Fx::from_int(32));
}

#[test]
fn a_hex_hashes_q_then_r() {
    let finish = |f: &dyn Fn(&mut StateHasher)| -> StateHash {
        let mut h = StateHasher::new();
        f(&mut h);
        h.finish()
    };
    let by_hand = finish(&|h| {
        h.write_i32(4);
        h.write_i32(-7);
    });
    assert_eq!(finish(&|h| h.write(&hex(4, -7))), by_hand);
    assert_ne!(
        finish(&|h| h.write(&hex(1, 2))),
        finish(&|h| h.write(&hex(2, 1)))
    );
    let json = serde_json::to_string(&hex(4, -7)).unwrap();
    assert_eq!(serde_json::from_str::<Hex>(&json).unwrap(), hex(4, -7));
}

#[test]
#[should_panic(expected = "a hex cell needs a width and height above one raw unit")]
fn a_cell_without_size_is_refused() {
    let _ = HexGrid::new(HexOrientation::FlatTop, HexOffset::Odd, Fx::ONE, Fx::ZERO);
}
