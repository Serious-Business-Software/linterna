//! Review fixes for cast shadows: a light touching an occluder still casts it, only lights with an edge in reach
//! use a shadow slot, a frame past the edge cap drops its shadows instead of leaking through dropped walls, and
//! the tile occluder helper refuses a region too large to scan.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::{Color, DrawItem, DrawList, OccluderShape, View};
use render::capture::Capturer;
use render::frame::{MAX_OCCLUDER_EDGES, MAX_SHADOW_LIGHTS};
use render::readback::RgbaImage;
use world::{Chunk, ChunkCoord, DrawError, Tile, TileCoord, TileMap, tile_occluder_segments};

/// 320x180 with half_height 9: 10 pixels per world unit, origin at pixel (160, 90).
const SIZE: [u32; 2] = [320, 180];
const BLACK: [f64; 4] = [0.0, 0.0, 0.0, 1.0];

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn vec2(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn floor() -> DrawList {
    let mut list = DrawList::default();
    list.push(
        1,
        false,
        DrawItem::Rect {
            center: pos(0, 0),
            half: vec2(20, 10),
            color: Color::White,
        },
    );
    list
}

fn light(center: WorldPos, radius: Fx) -> DrawItem {
    DrawItem::LightEx {
        center,
        radius,
        color: Color::White,
        intensity: 255,
        shadows: true,
    }
}

fn capture(list: &DrawList) -> RgbaImage {
    let view = View {
        center: pos(0, 0),
        half_height: Fx::from_int(9),
    };
    Capturer::new()
        .expect("gpu")
        .capture_with_ambient(list, &view, SIZE, BLACK, 0)
        .unwrap()
}

fn red_at(image: &RgbaImage, wx: f32, wy: f32) -> u8 {
    image.pixel((160.0 + wx * 10.0) as u32, (90.0 - wy * 10.0) as u32)[0]
}

/// A 2 by 6 block from (2, -3) to (4, 3).
fn block() -> DrawItem {
    DrawItem::Occluder {
        origin: pos(3, 0),
        shape: OccluderShape::rect(vec2(1, 3)),
    }
}

#[test]
fn a_light_on_a_block_face_still_shadows_behind_the_block() {
    let mut list = floor();
    list.push(2, false, block());
    list.push(3, false, light(pos(2, 0), Fx::from_int(8)));
    let image = capture(&list);
    assert!(red_at(&image, -1.0, 0.0) > 100, "the open side is lit");
    assert!(red_at(&image, 6.0, 0.0) <= 2, "behind the block is dark");
}

#[test]
fn a_light_on_a_block_corner_still_shadows_behind_the_block() {
    let mut list = floor();
    list.push(2, false, block());
    list.push(3, false, light(pos(2, 3), Fx::from_int(12)));
    let image = capture(&list);
    assert!(red_at(&image, -1.0, 2.0) > 100, "the open side is lit");
    assert!(
        red_at(&image, 3.5, -6.0) <= 2,
        "below the block, away from the light, is dark"
    );
}

#[test]
fn only_lights_with_an_edge_in_reach_use_a_shadow_slot() {
    let mut list = floor();
    // A full budget of shadow lights with no occluder in reach, on the left edge of the screen.
    for i in 0..MAX_SHADOW_LIGHTS {
        let y = i as i32 - 8;
        list.push(10 + i as u32, false, light(pos(-15, y), Fx::ratio(1, 2)));
    }
    list.push(
        2,
        false,
        DrawItem::Occluder {
            origin: pos(7, 0),
            shape: OccluderShape::Segments(vec![[vec2(0, -2), vec2(0, 2)]]),
        },
    );
    list.push(3, false, light(pos(5, 0), Fx::from_int(8)));
    let image = capture(&list);
    assert!(
        red_at(&image, 6.0, 0.0) > 100,
        "in front of the wall is lit"
    );
    assert!(
        red_at(&image, 8.5, 0.0) <= 2,
        "the light after the far ones still casts a shadow"
    );
}

#[test]
fn a_frame_past_the_edge_cap_draws_its_lights_without_shadows() {
    let mut list = floor();
    // More tiny edges than the cap, far from the light, before the wall in list order.
    let far = vec![[vec2(0, 0), vec2(1, 0)]; MAX_OCCLUDER_EDGES + 1];
    list.push(
        2,
        false,
        DrawItem::Occluder {
            origin: pos(-15, -8),
            shape: OccluderShape::Segments(far),
        },
    );
    list.push(
        3,
        false,
        DrawItem::Occluder {
            origin: pos(7, 0),
            shape: OccluderShape::Segments(vec![[vec2(0, -2), vec2(0, 2)]]),
        },
    );
    list.push(4, false, light(pos(5, 0), Fx::from_int(8)));
    let image = capture(&list);
    assert!(
        red_at(&image, 8.5, 0.0) > 100,
        "past the cap the light is unshadowed, never shadowed by a partial set of edges"
    );
}

#[test]
fn the_tile_helper_refuses_a_region_too_large_to_scan() {
    fn generate(_: u32, _: ChunkCoord) -> Chunk {
        Chunk::filled(Tile::EMPTY)
    }
    let map = TileMap::new(1, 1, generate);
    let min = TileCoord { x: 0, y: 0 };
    assert!(tile_occluder_segments(&map, min, TileCoord { x: 1023, y: 1023 }).is_ok());
    assert_eq!(
        tile_occluder_segments(&map, min, TileCoord { x: 2047, y: 1023 }).err(),
        Some(DrawError::InvalidBounds)
    );
}
