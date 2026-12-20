//! Sprite flashes in a frame (FX-2): a sprite, sprite rect or transformed sprite pushed with `push_flashed` has its
//! flash word (`Rgba::packed`) index for index with `Frame::sprites`, other sprites have 0, a frame without flashes
//! leaves `sprite_flashes` empty, and a flashed fill records nothing.

use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use game::{
    Atlas, AtlasRect, AtlasSprite, Color, DrawItem, DrawList, FillShape, Rgba, SourceRect, Space,
    SpriteId, View,
};
use render::draw_list::camera_for_view;
use render::frame::{Frame, build_frame};

const WHITE: Rgba = Rgba::rgb(255, 255, 255);
const RED_HALF: Rgba = Rgba::new(255, 0, 0, 128);

fn white() -> SpriteId {
    static ATLAS: Atlas = Atlas {
        pages: &[],
        rects: &[AtlasRect::new(0, 0, 0, 8, 8)],
        sprites: &[AtlasSprite::new("white", 0, 1)],
    };
    SpriteId::new(&ATLAS, 0)
}

fn pos(x: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::ZERO)
}

fn half() -> Vec2Fx {
    Vec2Fx::new(Fx::ONE, Fx::ONE)
}

fn sprite(x: i32) -> DrawItem {
    DrawItem::Sprite {
        center: pos(x),
        half: half(),
        sprite: white(),
        frame: 0,
        flip_x: false,
        tint: Color::White,
        layer: 0,
    }
}

fn sprite_rect(x: i32) -> DrawItem {
    DrawItem::SpriteRect {
        center: pos(x),
        half: half(),
        sprite: white(),
        frame: 0,
        source: SourceRect {
            x: 0,
            y: 0,
            w: 4,
            h: 4,
        },
        flip_x: false,
        tint: Color::White,
        layer: 0,
    }
}

fn sprite_ex(x: i32) -> DrawItem {
    DrawItem::SpriteEx {
        center: pos(x),
        half: half(),
        angle: Angle::from_degrees(30),
        scale: Vec2Fx::new(Fx::ONE, Fx::ONE),
        sprite: white(),
        frame: 0,
        flip_x: false,
        flip_y: false,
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

fn words(frame: &Frame) -> Vec<u32> {
    (0..frame.sprites.len())
        .map(|i| frame.sprite_flashes.get(i).copied().unwrap_or(0))
        .collect()
}

#[test]
fn flashed_sprites_carry_their_flash_words() {
    let mut list = DrawList::default();
    list.push(1, false, sprite(-6));
    list.push_flashed(Space::World, 2, false, sprite(-3), WHITE);
    list.push_flashed(Space::World, 3, false, sprite_rect(0), RED_HALF);
    list.push(4, false, sprite(3));
    list.push_flashed(Space::World, 5, false, sprite_ex(6), WHITE);
    let frame = frame_of(&list);
    assert_eq!(frame.sprites.len(), 5);
    let want = [0, WHITE.packed(), RED_HALF.packed(), 0, WHITE.packed()];
    assert_eq!(words(&frame), want);
    assert_eq!(frame.batches.len(), 2, "{:?}", frame.batches);
}

#[test]
fn a_frame_without_flashes_leaves_the_words_empty() {
    let mut list = DrawList::default();
    list.push(1, false, sprite(-6));
    list.push(2, false, sprite_ex(6));
    list.push_flashed(Space::World, 3, false, sprite(0), WHITE.with_alpha(0));
    let frame = frame_of(&list);
    assert_eq!(frame.sprites.len(), 3);
    assert!(
        frame.sprite_flashes.is_empty(),
        "{:?}",
        frame.sprite_flashes
    );
}

#[test]
fn a_flashed_fill_records_no_flash() {
    let mut list = DrawList::default();
    let fill = DrawItem::Fill {
        center: pos(0),
        half: half(),
        shape: FillShape::Rect,
        color: Rgba::rgb(10, 20, 30),
        layer: 0,
    };
    list.push_flashed(Space::World, 1, false, fill, WHITE);
    let frame = frame_of(&list);
    assert_eq!(frame.sprites.len(), 1);
    assert!(
        frame.sprite_flashes.is_empty(),
        "{:?}",
        frame.sprite_flashes
    );
}

#[test]
fn clear_forgets_the_flashes() {
    let mut list = DrawList::default();
    list.push_flashed(Space::World, 1, false, sprite(0), WHITE);
    let mut frame = frame_of(&list);
    assert_eq!(words(&frame), [WHITE.packed()]);
    frame.clear();
    assert!(frame.sprite_flashes.is_empty());
}
