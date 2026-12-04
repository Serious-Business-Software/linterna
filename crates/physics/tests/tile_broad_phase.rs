//! Broad-phase candidates for bounded tile occupancy.

use physics::*;

fn half() -> Fx {
    Fx::ONE.div(Fx::from_int(2))
}

fn quarter() -> Fx {
    Fx::ONE.div(Fx::from_int(4))
}

fn tile(x: i32, y: i32) -> TileCoord {
    TileCoord { x, y }
}

fn circle(center: Vec2Fx) -> Convex {
    place_shape(
        &ConvexShape::Circle { radius: quarter() },
        center,
        Angle(0),
        LocalPose::default(),
    )
}

fn pair(a: u64, b: u64) -> (ColliderId, ColliderId) {
    (ColliderId(a), ColliderId(b))
}

fn bounds(min: TileCoord, size: [u32; 2]) -> TileRect {
    TileRect { min, size }
}

#[test]
fn tile_candidates_use_each_solid_cell_not_the_whole_rectangle() {
    let solid = vec![tile(0, 0), tile(3, 0)];
    let mut broad = BroadPhase::new();
    broad.insert_tiles(ColliderId(1), BodyId(1), bounds(tile(0, 0), [4, 1]), &solid);
    broad.insert(
        ColliderId(2),
        BodyId(2),
        &circle(Vec2Fx::new(half(), half())),
    );
    broad.insert(
        ColliderId(3),
        BodyId(3),
        &circle(Vec2Fx::new(Fx(98_304), half())),
    );
    broad.insert(
        ColliderId(4),
        BodyId(4),
        &circle(Vec2Fx::new(Fx(229_376), half())),
    );
    assert_eq!(broad.pairs(), vec![pair(1, 2), pair(1, 4)]);

    let mut empty = BroadPhase::new();
    empty.insert_tile_map(ColliderId(5), BodyId(5), bounds(tile(0, 0), [4, 1]), &[]);
    empty.insert(
        ColliderId(6),
        BodyId(6),
        &circle(Vec2Fx::new(Fx(32_768), half())),
    );
    assert!(empty.pairs().is_empty());
}

#[test]
fn a_shape_spanning_two_cells_yields_one_candidate_pair() {
    let solid = vec![tile(0, 0), tile(1, 0)];
    let mut broad = BroadPhase::new();
    broad.insert_tiles(ColliderId(1), BodyId(1), bounds(tile(0, 0), [2, 1]), &solid);
    let large = place_shape(
        &ConvexShape::Circle {
            radius: Fx::from_int(2),
        },
        Vec2Fx::new(Fx::ONE, half()),
        Angle(0),
        LocalPose::default(),
    );
    broad.insert(ColliderId(2), BodyId(2), &large);
    assert_eq!(broad.pairs(), vec![pair(1, 2)]);
}

#[test]
fn tile_candidates_cover_negative_cells_and_ignore_insertion_order() {
    let solid = vec![tile(-1, -1), tile(0, 0)];
    let first = circle(Vec2Fx::new(half().neg(), half().neg()));
    let second = circle(Vec2Fx::new(half(), half()));
    let expected = vec![pair(1, 2), pair(1, 3)];

    let mut forward = BroadPhase::new();
    forward.insert_tiles(
        ColliderId(1),
        BodyId(1),
        bounds(tile(-1, -1), [2, 2]),
        &solid,
    );
    forward.insert(ColliderId(2), BodyId(2), &first);
    forward.insert(ColliderId(3), BodyId(3), &second);
    assert_eq!(forward.pairs(), expected);

    let mut backward = BroadPhase::new();
    backward.insert(ColliderId(3), BodyId(3), &second);
    backward.insert(ColliderId(2), BodyId(2), &first);
    backward.insert_tile_map(
        ColliderId(1),
        BodyId(1),
        bounds(tile(-1, -1), [2, 2]),
        &solid,
    );
    assert_eq!(backward.pairs(), expected);
}

#[test]
fn overlapping_tile_maps_pair_once_and_removal_clears_their_cells() {
    let one = vec![tile(0, 0)];
    let two = vec![tile(0, 0), tile(1, 0)];
    let mut broad = BroadPhase::new();
    broad.insert_tiles(ColliderId(1), BodyId(1), bounds(tile(0, 0), [1, 1]), &one);
    broad.insert_tiles(ColliderId(2), BodyId(2), bounds(tile(0, 0), [2, 1]), &two);
    assert_eq!(broad.pairs(), vec![pair(1, 2)]);
    broad.remove(ColliderId(1));
    assert!(broad.pairs().is_empty());
    assert_eq!(broad.body(ColliderId(2)), Some(BodyId(2)));
    assert_eq!(broad.len(), 1);
}

#[test]
fn a_tile_collider_shape_can_be_inserted_directly() {
    let solid = vec![tile(1, 1)];
    let shape = ColliderShape::TileMap {
        bounds: bounds(tile(1, 1), [1, 1]),
        solid,
    };
    let mut broad = BroadPhase::new();
    broad.insert_tile_shape(ColliderId(7), BodyId(7), &shape);
    broad.insert(
        ColliderId(8),
        BodyId(8),
        &circle(Vec2Fx::new(Fx(98_304), Fx(98_304))),
    );
    assert_eq!(broad.pairs(), vec![pair(7, 8)]);
}
