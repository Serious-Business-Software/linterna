use fixed::{Fx, Vec2Fx, WorldPos};
use world::{Hex, HexGrid, HexOffset, HexOrientation, TileCoord};

fn hex(q: i32, r: i32) -> Hex {
    Hex::new(q, r)
}

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn pointy() -> HexGrid {
    HexGrid::new(
        HexOrientation::PointyTop,
        HexOffset::Odd,
        Fx::from_int(28),
        Fx::from_int(32),
    )
}

fn flat() -> HexGrid {
    HexGrid::new(
        HexOrientation::FlatTop,
        HexOffset::Even,
        Fx::from_int(32),
        Fx::from_int(28),
    )
}

/// Every layout, including Tiled-style side lengths shorter and longer than the regular one.
fn grids() -> Vec<HexGrid> {
    let mut out = Vec::new();
    for grid in [pointy(), flat()] {
        for side in [None, Some(0), Some(8), Some(24)] {
            out.push(match side {
                None => grid,
                Some(side) => grid.with_side(Fx::from_int(side)),
            });
        }
    }
    out
}

/// The point `num / den` of the way from `from` to `to`.
fn toward(from: WorldPos, to: WorldPos, num: i64, den: i64) -> WorldPos {
    let d = from.delta_to(to);
    let part = |v: Fx| Fx((i64::from(v.raw()) * num / den) as i32);
    from.offset(Vec2Fx::new(part(d.x), part(d.y)))
}

#[test]
fn centres_follow_the_layout() {
    let pointy = pointy();
    assert_eq!(pointy.center(hex(0, 0)), pos(0, 0));
    assert_eq!(pointy.center(hex(1, 0)), pos(28, 0));
    assert_eq!(pointy.center(hex(0, 1)), pos(14, -24));
    assert_eq!(pointy.center(hex(-1, 2)), pos(0, -48));
    assert_eq!(pointy.tile_center(TileCoord { x: 0, y: 2 }), pos(0, -48));
    let flat = flat();
    assert_eq!(flat.center(hex(1, 0)), pos(24, -14));
    assert_eq!(flat.center(hex(0, 1)), pos(0, -28));
    assert_eq!(flat.center(hex(1, -1)), pos(24, 14));
}

#[test]
fn corners_go_counter_clockwise() {
    assert_eq!(
        pointy().corners(hex(0, 0)),
        [
            pos(14, 8),
            pos(0, 16),
            pos(-14, 8),
            pos(-14, -8),
            pos(0, -16),
            pos(14, -8)
        ]
    );
    assert_eq!(
        flat().corners(hex(0, 0)),
        [
            pos(16, 0),
            pos(8, 14),
            pos(-8, 14),
            pos(-16, 0),
            pos(-8, -14),
            pos(8, -14)
        ]
    );
}

#[test]
fn points_inside_a_cell_pick_it() {
    for grid in grids() {
        for cell in hex(1, -1).within(4) {
            let center = grid.center(cell);
            assert_eq!(grid.hex_at(center), cell, "{grid:?}");
            assert_eq!(grid.tile_at(center), grid.to_offset(cell));
            for corner in grid.corners(cell) {
                assert_eq!(grid.hex_at(toward(center, corner, 9, 10)), cell, "{grid:?}");
            }
        }
    }
    let far = hex(100_000, -50_000);
    assert_eq!(pointy().hex_at(pointy().center(far)), far);
    assert_eq!(flat().hex_at(flat().center(far)), far);
}

#[test]
fn points_just_past_an_edge_pick_the_neighbour_across_it() {
    for grid in grids() {
        let cell = hex(-2, 3);
        let center = grid.center(cell);
        let corners = grid.corners(cell);
        for k in 0..6 {
            let mid = toward(corners[k], corners[(k + 1) % 6], 1, 2);
            let past = toward(center, mid, 21, 20);
            assert_eq!(grid.hex_at(past), cell.neighbor(k + 1), "{grid:?} edge {k}");
            let before = toward(center, mid, 19, 20);
            assert_eq!(grid.hex_at(before), cell, "{grid:?} edge {k}");
        }
    }
}
