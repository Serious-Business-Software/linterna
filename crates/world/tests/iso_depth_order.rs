use fixed::{Fx, WorldPos};
use world::{IsoBox, IsoGrid, TileCoord, iso_depth_order};

fn grid() -> IsoGrid {
    IsoGrid::new(Fx::from_int(2), Fx::ONE)
}

/// A sim point from eighths of a tile.
fn sim(x8: i32, y8: i32) -> WorldPos {
    WorldPos::from_units(Fx::ratio(x8, 8), Fx::ratio(y8, 8))
}

fn tile(x: i32, y: i32) -> TileCoord {
    TileCoord { x, y }
}

fn block(x: i32, y: i32) -> IsoBox {
    IsoBox::tile(tile(x, y), Fx::ZERO, Fx::ONE)
}

fn unit(x8: i32, y8: i32, z: i32) -> IsoBox {
    IsoBox::point(sim(x8, y8), Fx::from_int(z), Fx::ratio(3, 2))
}

/// Where each input index lands in the order.
fn rank(order: &[usize]) -> Vec<usize> {
    let mut rank = vec![usize::MAX; order.len()];
    for (at, &i) in order.iter().enumerate() {
        rank[i] = at;
    }
    rank
}

#[test]
fn blocks_draw_from_the_top_of_the_map_down() {
    let boxes = [block(1, 1), block(0, 0), block(1, 0), block(0, 1)];
    assert_eq!(iso_depth_order(grid(), &boxes), vec![1, 2, 3, 0]);
}

#[test]
fn a_unit_draws_between_the_block_behind_it_and_the_one_in_front() {
    let boxes = [block(2, 0), unit(12, 4, 0), block(0, 0)];
    assert_eq!(iso_depth_order(grid(), &boxes), vec![2, 1, 0]);
}

#[test]
fn a_unit_on_top_of_a_block_draws_after_it() {
    let boxes = [unit(4, 4, 1), block(0, 0)];
    assert_eq!(iso_depth_order(grid(), &boxes), vec![1, 0]);
}

#[test]
fn a_long_wall_draws_behind_a_unit_in_front_of_it() {
    // The wall's footprint centre is farther down the map than the unit's, so a sort by one key
    // would draw the unit first and the wall over it.
    let wall = IsoBox::tiles(tile(5, 0), tile(0, 0), Fx::ZERO, Fx::ONE);
    let in_front = unit(12, 12, 0);
    assert_eq!(iso_depth_order(grid(), &[in_front, wall]), vec![1, 0]);
    let behind = unit(12, -4, 0);
    assert_eq!(iso_depth_order(grid(), &[wall, behind]), vec![1, 0]);
}

#[test]
fn a_room_of_walls_units_and_props_keeps_every_constraint() {
    let mut boxes = vec![
        IsoBox::tiles(tile(0, 0), tile(6, 0), Fx::ZERO, Fx::from_int(2)),
        IsoBox::tiles(tile(0, 1), tile(0, 6), Fx::ZERO, Fx::from_int(2)),
        IsoBox::tiles(tile(3, 3), tile(4, 3), Fx::ZERO, Fx::ratio(1, 2)),
    ];
    for (x8, y8) in [(12, 12), (28, 20), (36, 36), (20, 30), (44, 12)] {
        boxes.push(unit(x8, y8, 0));
    }
    let order = iso_depth_order(grid(), &boxes);
    let mut sorted = order.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, (0..boxes.len()).collect::<Vec<_>>());
    let rank = rank(&order);
    // Both walls before everything inside the room; the table (2) before the unit in front of
    // it (5, at y 4.5) and after the unit behind it (4, at y 2.5).
    for inside in 2..boxes.len() {
        assert!(
            rank[0] < rank[inside] && rank[1] < rank[inside],
            "{order:?}"
        );
    }
    assert!(rank[2] < rank[5], "{order:?}");
    assert!(rank[4] < rank[2], "{order:?}");
    assert_eq!(iso_depth_order(grid(), &boxes), order);
}

#[test]
fn boxes_far_apart_draw_top_first_then_in_input_order() {
    let boxes = [
        block(20, 20),
        block(-20, -20),
        block(0, 0),
        block(5, -5),
        block(-5, 5),
    ];
    assert_eq!(iso_depth_order(grid(), &boxes), vec![1, 2, 3, 4, 0]);
    assert!(iso_depth_order(grid(), &[]).is_empty());
}

#[test]
fn intersecting_boxes_still_get_a_fixed_order() {
    let boxes = [
        IsoBox::tiles(tile(0, 0), tile(2, 0), Fx::ZERO, Fx::ONE),
        IsoBox::tiles(tile(1, -1), tile(1, 1), Fx::ZERO, Fx::ONE),
        unit(8, 4, 0),
    ];
    let order = iso_depth_order(grid(), &boxes);
    let mut sorted = order.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, vec![0, 1, 2]);
    assert_eq!(iso_depth_order(grid(), &boxes), order);
}

#[test]
fn both_diagonals_keep_depth_and_input_ties() {
    for n in [31, 32, 65, 256] {
        let vertical: Vec<_> = (0..n).rev().map(|i| block(i, i)).collect();
        let horizontal: Vec<_> = (0..n).rev().map(|i| block(i, -i)).collect();
        let ids: Vec<_> = (0..vertical.len()).collect();
        assert_eq!(iso_depth_order(grid(), &horizontal), ids);
        assert_eq!(
            iso_depth_order(grid(), &vertical),
            ids.into_iter().rev().collect::<Vec<_>>()
        );
    }
}

#[test]
fn sweeping_vertically_keeps_wall_constraints() {
    let mut boxes = vec![
        unit(12, 12, 0),
        IsoBox::tiles(tile(5, 0), tile(0, 0), Fx::ZERO, Fx::ONE),
    ];
    boxes.extend((20..120).map(|i| block(i, i)));
    let order = iso_depth_order(grid(), &boxes);
    assert_eq!(&order[..2], &[1, 0]);
}
