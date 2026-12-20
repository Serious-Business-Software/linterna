//! CL contract rule 14 and decision 4, on the CPU: a frame records where each world sprite's normal map is
//! (`Frame::sprite_normals`, index for index with `sprites`), found through `Atlas::normal_of`: the normal map's
//! frame rectangle (the same source rectangle within it for `SpriteRect`), its page and 1 for mapped. Unmapped and
//! screen sprites have none, and a frame of an atlas without normal maps has an empty `sprite_normals`.

use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use game::{
    Atlas, AtlasRect, AtlasSprite, Color, DrawItem, DrawList, SourceRect, Space, SpriteId, View,
};
use render::draw_list::camera_for_view;
use render::frame::{Frame, build_frame};
use render::readback::RgbaImage;

fn leak<T>(v: Vec<T>) -> &'static [T] {
    Box::leak(v.into_boxed_slice())
}

/// `hero` (two 4x4 frames) with a normal map on the row below, and `plain` without one, on one 16x8 page.
fn mapped_atlas() -> &'static Atlas {
    static ATLAS: std::sync::OnceLock<&'static Atlas> = std::sync::OnceLock::new();
    ATLAS.get_or_init(|| atlas(true))
}

/// The same images without the normal map.
fn bare_atlas() -> &'static Atlas {
    static ATLAS: std::sync::OnceLock<&'static Atlas> = std::sync::OnceLock::new();
    ATLAS.get_or_init(|| atlas(false))
}

fn atlas(normals: bool) -> &'static Atlas {
    let page = RgbaImage {
        width: 16,
        height: 8,
        pixels: [255; 4].repeat(128),
    };
    let bytes: &'static [u8] = Box::leak(page.png_bytes().unwrap().into_boxed_slice());
    let mut sprites = vec![
        AtlasSprite::new("hero", 0, 2),
        AtlasSprite::new("plain", 2, 1),
    ];
    if normals {
        sprites.push(AtlasSprite::new("hero#normal", 3, 2));
    }
    Box::leak(Box::new(Atlas {
        pages: leak(vec![bytes]),
        rects: leak(vec![
            AtlasRect::new(0, 0, 0, 4, 4),
            AtlasRect::new(0, 4, 0, 4, 4),
            AtlasRect::new(0, 8, 0, 4, 4),
            AtlasRect::new(0, 0, 4, 4, 4),
            AtlasRect::new(0, 4, 4, 4, 4),
        ]),
        sprites: leak(sprites),
    }))
}

fn pos(x: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::ZERO)
}

fn half() -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(1), Fx::from_int(1))
}

fn sprite(x: i32, sprite: SpriteId, frame: u16) -> DrawItem {
    DrawItem::Sprite {
        center: pos(x),
        half: half(),
        sprite,
        frame,
        flip_x: false,
        tint: Color::White,
        layer: 0,
    }
}

fn frame_of(list: &DrawList) -> Frame {
    let view = View {
        center: pos(0),
        half_height: Fx::from_int(9),
    };
    let mut frame = Frame::default();
    build_frame(
        list,
        list,
        1.0,
        &camera_for_view(&view, 16.0 / 9.0),
        &mut frame,
    );
    frame
}

fn entry(frame: &Frame, i: usize) -> [u32; 4] {
    frame.sprite_normals.get(i).copied().unwrap_or_default()
}

fn pair(a: u32, b: u32) -> u32 {
    a | b << 16
}

#[test]
fn world_sprites_record_their_normal_frames() {
    let atlas = mapped_atlas();
    let (hero, plain) = (
        atlas.sprite("hero").unwrap(),
        atlas.sprite("plain").unwrap(),
    );
    let mut list = DrawList::default();
    list.push(1, false, sprite(-6, hero, 0));
    list.push(2, false, sprite(-3, plain, 0));
    list.push(3, false, sprite(0, hero, 1));
    let rect = DrawItem::SpriteRect {
        center: pos(3),
        half: half(),
        sprite: hero,
        frame: 1,
        source: SourceRect {
            x: 1,
            y: 2,
            w: 3,
            h: 2,
        },
        flip_x: true,
        tint: Color::White,
        layer: 0,
    };
    list.push(4, false, rect);
    let ex = DrawItem::SpriteEx {
        center: pos(6),
        half: half(),
        sprite: hero,
        frame: 0,
        flip_x: false,
        flip_y: true,
        angle: Angle::from_degrees(90),
        scale: Vec2Fx::new(Fx::ONE, Fx::ONE),
        tint: Color::White,
        layer: 0,
    };
    list.push(5, false, ex);
    let frame = frame_of(&list);
    assert_eq!(frame.sprites.len(), 5);
    assert_eq!(entry(&frame, 0), [pair(0, 4), pair(4, 4), 0, 1]);
    assert_eq!(entry(&frame, 1), [0; 4]);
    assert_eq!(entry(&frame, 2), [pair(4, 4), pair(4, 4), 0, 1]);
    assert_eq!(entry(&frame, 3), [pair(5, 6), pair(3, 2), 0, 1]);
    assert_eq!(entry(&frame, 4), [pair(0, 4), pair(4, 4), 0, 1]);
}

#[test]
fn screen_and_unmapped_sprites_have_no_normal_frames() {
    let atlas = mapped_atlas();
    let mut list = DrawList::default();
    list.push(1, false, sprite(-6, atlas.sprite("plain").unwrap(), 0));
    list.push_in(
        Space::Screen,
        2,
        false,
        sprite(100, atlas.sprite("hero").unwrap(), 0),
    );
    let frame = frame_of(&list);
    assert_eq!(frame.sprites.len(), 2);
    assert!(
        frame.sprite_normals.iter().all(|e| e[3] == 0),
        "{:?}",
        frame.sprite_normals
    );
}

#[test]
fn an_atlas_without_normal_maps_records_none() {
    let atlas = bare_atlas();
    let mut list = DrawList::default();
    list.push(1, false, sprite(-6, atlas.sprite("hero").unwrap(), 0));
    list.push(2, false, sprite(0, atlas.sprite("plain").unwrap(), 0));
    let frame = frame_of(&list);
    assert_eq!(frame.sprites.len(), 2);
    assert!(frame.sprite_normals.is_empty());
}
