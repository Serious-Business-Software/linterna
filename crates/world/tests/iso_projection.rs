use fixed::{Fx, WorldPos};
use world::{IsoGrid, TileCoord};

/// A 2:1 grid whose diamonds are two units wide and one tall.
fn grid() -> IsoGrid {
    IsoGrid::new(Fx::from_int(2), Fx::ONE)
}

/// A position from eighths of a unit.
fn at(x8: i32, y8: i32) -> WorldPos {
    WorldPos::from_units(Fx::ratio(x8, 8), Fx::ratio(y8, 8))
}

fn tile(x: i32, y: i32) -> TileCoord {
    TileCoord { x, y }
}

#[test]
fn sim_points_project_onto_diamonds() {
    let grid = grid();
    assert_eq!(grid.half_w(), Fx::ONE);
    assert_eq!(grid.half_h(), Fx::ratio(1, 2));
    assert_eq!(grid.level(), Fx::ONE);
    assert_eq!(grid.to_draw(at(0, 0)), at(0, 0));
    assert_eq!(grid.to_draw(at(8, 0)), at(8, -4));
    assert_eq!(grid.to_draw(at(0, 8)), at(-8, -4));
    assert_eq!(grid.tile_center(tile(2, 1)), at(8, -16));
    assert_eq!(
        grid.corners(tile(0, 0)),
        [at(0, 0), at(8, -4), at(0, -8), at(-8, -4)]
    );
}

#[test]
fn draw_points_map_back_to_sim_points() {
    let grid = grid();
    for sim in [at(18, -12), at(-5, 7), at(0, 0), at(80, 3)] {
        assert_eq!(grid.from_draw(grid.to_draw(sim)), sim);
    }
}

#[test]
fn every_tile_centre_picks_its_own_tile() {
    let grid = grid();
    for y in -4..5 {
        for x in -4..5 {
            assert_eq!(grid.tile_at(grid.tile_center(tile(x, y))), Some(tile(x, y)));
        }
    }
    let far = tile(1_000_000, -2_000_000);
    assert_eq!(grid.tile_at(grid.tile_center(far)), Some(far));
}

#[test]
fn picking_follows_the_diamond_edges_exactly() {
    let grid = grid();
    let tiny = Fx(1);
    let draw = |x: Fx, y: Fx| WorldPos::from_units(x, y);
    // The top corner of tile (0, 0) is the origin: just below it is that tile, just above is
    // the tile up the screen from it.
    assert_eq!(grid.tile_at(draw(Fx::ZERO, Fx::ZERO)), Some(tile(0, 0)));
    assert_eq!(grid.tile_at(draw(Fx::ZERO, tiny.neg())), Some(tile(0, 0)));
    assert_eq!(grid.tile_at(draw(Fx::ZERO, tiny)), Some(tile(-1, -1)));
    // Across the right corner of tile (0, 0) lies tile (1, -1).
    let mid = Fx::ratio(-1, 2);
    assert_eq!(grid.tile_at(draw(Fx::ratio(9, 10), mid)), Some(tile(0, 0)));
    assert_eq!(
        grid.tile_at(draw(Fx::ratio(11, 10), mid)),
        Some(tile(1, -1))
    );
    // Along the lower right edge, between tiles (0, 0) and (1, 0).
    assert_eq!(
        grid.tile_at(draw(Fx::ratio(1, 2), Fx::ratio(-3, 4).add(tiny))),
        Some(tile(0, 0))
    );
    assert_eq!(
        grid.tile_at(draw(Fx::ratio(1, 2), Fx::ratio(-3, 4).sub(tiny))),
        Some(tile(1, 0))
    );
}

#[test]
fn raised_points_draw_higher_and_pick_on_their_level() {
    let grid = grid();
    let raised = grid.to_draw_at(at(4, 4), Fx::from_int(2));
    assert_eq!(raised, at(0, 12));
    assert_eq!(
        grid.tile_at_level(raised, Fx::from_int(2)),
        Some(tile(0, 0))
    );
    assert_eq!(grid.tile_at(raised), Some(tile(-2, -2)));
    let low = grid.with_level(Fx::ratio(1, 2));
    assert_eq!(low.to_draw_at(at(4, 4), Fx::from_int(2)), at(0, 4));
    for z in [-3, 0, 1, 5] {
        let z = Fx::from_int(z);
        let t = tile(3, -2);
        assert_eq!(
            grid.tile_at_level(grid.to_draw_at(t.center(), z), z),
            Some(t)
        );
    }
}

#[test]
fn manhattan_and_chebyshev_count_steps() {
    assert_eq!(tile(1, 2).manhattan(tile(4, -2)), 7);
    assert_eq!(tile(1, 2).chebyshev(tile(4, -2)), 4);
    assert_eq!(tile(3, 3).manhattan(tile(3, 3)), 0);
    let low = tile(i32::MIN, i32::MIN);
    let high = tile(i32::MAX, i32::MAX);
    assert_eq!(low.manhattan(high), u32::MAX);
    assert_eq!(low.chebyshev(high), u32::MAX);
}

#[test]
#[should_panic(expected = "an iso tile needs a width and height above one raw unit")]
fn a_tile_without_size_is_refused() {
    let _ = IsoGrid::new(Fx(1), Fx::ONE);
}
