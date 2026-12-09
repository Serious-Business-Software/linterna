//! Tests moving a box by its centre and half size through a map.

use fixed::{Fx, Vec2Fx, WorldPos};
use world::{
    Chunk, ChunkCoord, QueryError, Tile, TileCoord, TileMap, WorldAabb, move_box, sweep_aabb,
};

const WALL: Tile = Tile {
    id: 1,
    solid: true,
    opaque: true,
};

fn half_units(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(
        Fx::from_int(x) / Fx::from_int(2),
        Fx::from_int(y) / Fx::from_int(2),
    )
}

fn empty(_: u32, _: ChunkCoord) -> Chunk {
    Chunk::filled(Tile::EMPTY)
}

fn walled() -> TileMap {
    let mut map = TileMap::new(1, 1, empty);
    map.set(TileCoord { x: 3, y: 0 }, WALL);
    map
}

fn half() -> Vec2Fx {
    Vec2Fx::new(Fx::ONE / Fx::from_int(4), Fx::ONE / Fx::from_int(4))
}

#[test]
fn a_free_move_lands_on_the_new_centre() {
    let moved = move_box(
        &walled(),
        half_units(1, 1),
        half(),
        Vec2Fx::new(Fx::ONE, Fx::ONE),
    )
    .unwrap();
    assert_eq!(moved.center, half_units(3, 3));
    assert_eq!(moved.blocked, [false, false]);
    assert!(!moved.hit());
}

#[test]
fn a_blocked_move_stops_at_the_wall_and_slides_on() {
    let start = half_units(1, 1);
    let delta = Vec2Fx::new(Fx::from_int(4), Fx::ONE / Fx::from_int(2));
    let moved = move_box(&walled(), start, half(), delta).unwrap();
    assert_eq!(moved.blocked, [true, false]);
    assert!(moved.hit());
    let x = Fx::from_int(3) - Fx::ONE / Fx::from_int(4);
    assert_eq!(moved.center, WorldPos::from_units(x, Fx::ONE));

    let bounds = WorldAabb::new(start - half(), start + half()).unwrap();
    let swept = sweep_aabb(&walled(), bounds, delta).unwrap();
    assert_eq!(moved.center, swept.bounds.min() + half());
}

#[test]
fn errors_pass_through() {
    let zero = Vec2Fx::new(Fx::ZERO, Fx::ZERO);
    assert_eq!(
        move_box(&walled(), half_units(1, 1), zero, zero),
        Err(QueryError::InvalidBounds)
    );
    assert_eq!(
        move_box(&walled(), half_units(7, 1), half(), zero),
        Err(QueryError::InitialOverlap)
    );
}
