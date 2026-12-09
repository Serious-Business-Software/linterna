//! Tests vision cones and the saturating tile lookup.

use fixed::{Fx, Vec2Fx, WorldPos};
use world::{Chunk, ChunkCoord, Tile, TileCoord, TileMap, ViewCone, in_view_cone, line_of_sight};

const WALL: Tile = Tile {
    id: 1,
    solid: true,
    opaque: true,
};

fn empty(_: u32, _: ChunkCoord) -> Chunk {
    Chunk::filled(Tile::EMPTY)
}

fn at(x: i32, y: i32) -> WorldPos {
    TileCoord { x, y }.center()
}

fn right() -> Vec2Fx {
    Vec2Fx::new(Fx::ONE, Fx::ZERO)
}

fn cone(min_cos: Fx) -> ViewCone {
    ViewCone {
        range: Fx::from_int(6),
        min_cos,
        near: Fx::ONE + Fx::ONE / Fx::from_int(2),
    }
}

#[test]
fn a_half_plane_cone_sees_ahead_and_beside_but_not_behind() {
    let map = TileMap::new(0, 0, empty);
    let half = cone(Fx::ZERO);
    assert!(in_view_cone(&map, at(0, 0), right(), at(5, 3), half));
    assert!(
        in_view_cone(&map, at(0, 0), right(), at(0, 4), half),
        "square to the side"
    );
    assert!(
        !in_view_cone(&map, at(0, 0), right(), at(-3, 0), half),
        "behind"
    );
    assert!(
        in_view_cone(&map, at(0, 0), right(), at(-1, 0), half),
        "near enough to notice"
    );
    assert!(
        in_view_cone(&map, at(0, 0), right(), at(6, 0), half),
        "the range is inclusive"
    );
    assert!(
        !in_view_cone(&map, at(0, 0), right(), at(6, 1), half),
        "out of range"
    );
    assert!(
        in_view_cone(&map, at(0, 0), right(), at(0, 0), half),
        "the viewer's own spot"
    );
}

#[test]
fn a_narrow_cone_uses_its_cosine() {
    let map = TileMap::new(0, 0, empty);
    let narrow = cone(Fx::ratio(7, 10));
    assert!(
        in_view_cone(&map, at(0, 0), right(), at(4, 2), narrow),
        "about 27 degrees off"
    );
    assert!(
        !in_view_cone(&map, at(0, 0), right(), at(3, 4), narrow),
        "about 53 degrees off"
    );
    let diagonal = Vec2Fx::new(Fx::ONE, Fx::ONE);
    assert!(
        in_view_cone(&map, at(0, 0), diagonal, at(3, 4), narrow),
        "facings need not be unit length"
    );
    let around = cone(-Fx::ONE);
    assert!(in_view_cone(&map, at(0, 0), right(), at(-5, 0), around));
}

#[test]
fn rock_blocks_the_cone_like_line_of_sight() {
    let mut map = TileMap::new(0, 0, empty);
    map.set(TileCoord { x: 2, y: 0 }, WALL);
    let half = cone(Fx::ZERO);
    assert_eq!(line_of_sight(&map, at(0, 0), at(4, 0)), Ok(false));
    assert!(!in_view_cone(&map, at(0, 0), right(), at(4, 0), half));
    let wide_near = ViewCone {
        near: Fx::from_int(3),
        ..half
    };
    assert!(
        in_view_cone(&map, at(5, 0), right(), at(3, 0), wide_near),
        "near and open"
    );
    assert!(
        !in_view_cone(&map, at(3, 0), right(), at(1, 0), wide_near),
        "near but walled off"
    );
}

#[test]
fn a_saturating_tile_lookup_clamps_far_positions() {
    let near = WorldPos::from_units(Fx::from_int(-3) / Fx::from_int(2), Fx::from_int(7));
    assert_eq!(
        TileCoord::from_world_pos_saturating(near),
        TileCoord { x: -2, y: 7 }
    );
    assert_eq!(
        TileCoord::from_world_pos(near),
        Some(TileCoord { x: -2, y: 7 })
    );
    let far = WorldPos {
        chunk: [i32::MAX, i32::MIN],
        local: [Fx::ZERO, Fx::ZERO],
    };
    assert_eq!(TileCoord::from_world_pos(far), None);
    assert_eq!(
        TileCoord::from_world_pos_saturating(far),
        TileCoord {
            x: i32::MAX,
            y: i32::MIN
        }
    );
}
