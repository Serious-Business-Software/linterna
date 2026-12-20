//! Transformed items in a frame: position and shortest-arc angle interpolation, scale, flips and snap.

use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use game::{Atlas, AtlasRect, AtlasSprite, Color, DrawItem, DrawList, SpriteId, View};
use render::draw_list::camera_for_view;
use render::frame::{Frame, build_frame};

static ATLAS: Atlas = Atlas {
    pages: &[],
    rects: &[AtlasRect::new(2, 10, 20, 6, 4)],
    sprites: &[AtlasSprite::new("box", 0, 1)],
};

const BOX: SpriteId = SpriteId::new(&ATLAS, 0);

fn pos(x: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::ZERO)
}

fn rect(x: i32, angle: u32) -> DrawItem {
    DrawItem::RectEx {
        center: pos(x),
        half: Vec2Fx::new(Fx::ONE, Fx(1 << 15)),
        angle: Angle(angle),
        scale: Vec2Fx::new(Fx::from_int(2), Fx::from_int(3)),
        color: Color::Green,
    }
}

fn sprite(x: i32, angle: u32) -> DrawItem {
    DrawItem::SpriteEx {
        center: pos(x),
        half: Vec2Fx::new(Fx::ONE, Fx(1 << 15)),
        angle: Angle(angle),
        scale: Vec2Fx::new(Fx::from_int(2), Fx::from_int(4)),
        sprite: BOX,
        frame: 7,
        flip_x: false,
        flip_y: true,
        tint: Color::Red,
        layer: 2,
    }
}

fn frame(prev: &DrawList, curr: &DrawList, t: f32) -> Frame {
    let camera = camera_for_view(
        &View {
            center: pos(0),
            half_height: Fx::from_int(9),
        },
        16.0 / 9.0,
    );
    let mut frame = Frame::default();
    build_frame(prev, curr, t, &camera, &mut frame);
    frame
}

#[test]
fn transformed_rects_interpolate_position_and_take_the_short_arc_across_zero() {
    let mut prev = DrawList::default();
    prev.push(1, false, rect(0, 65500 << 16));
    let mut curr = DrawList::default();
    curr.push(1, false, rect(4, 10 << 16));
    let f = frame(&prev, &curr, 0.5);
    assert_eq!(f.shapes.len(), 1);
    let s = f.shapes[0];
    assert_eq!(s.pos, [2.0, 0.0]);
    assert_eq!(s.transformed_angle().bits(), 65523 << 16);
    assert_eq!(s.extra, 32 | 24 << 16, "half is scaled per axis");
    let reverse = frame(&curr, &prev, 0.5);
    assert_eq!(reverse.shapes[0].transformed_angle().bits(), 65523 << 16);
}

#[test]
fn transformed_sprites_interpolate_and_keep_frame_tint_scale_and_both_flips() {
    let mut prev = DrawList::default();
    prev.push(2, false, sprite(0, 65500 << 16));
    let mut curr = DrawList::default();
    curr.push(2, false, sprite(4, 10 << 16));
    let f = frame(&prev, &curr, 0.5);
    assert_eq!(f.sprites.len(), 1);
    let s = f.sprites[0];
    assert_eq!(s.pos, [2.0, 0.0]);
    assert_eq!(s.transformed_angle().bits(), 65523 << 16);
    assert_eq!(s.half, [2.0, 2.0]);
    assert_eq!(s.rect, [10 | 20 << 16, 6 | 4 << 16]);
    assert_eq!(s.transformed_page(), 2);
    assert_eq!(s.transformed_tint(), Color::Red.palette_index().unwrap());
    assert!(!s.transformed_flip_x() && s.transformed_flip_y());
}

#[test]
fn snap_uses_the_current_angle_and_a_kind_change_does_not_interpolate() {
    let mut prev = DrawList::default();
    prev.push(3, false, rect(0, 0));
    let mut snapped = DrawList::default();
    snapped.push(3, true, rect(4, 2000 << 16));
    let f = frame(&prev, &snapped, 0.5);
    assert_eq!(f.shapes[0].pos, [4.0, 0.0]);
    assert_eq!(f.shapes[0].transformed_angle().bits(), 2000 << 16);
    let mut other = DrawList::default();
    other.push(3, false, sprite(4, 2000 << 16));
    let g = frame(&prev, &other, 0.5);
    assert_eq!(g.sprites[0].pos, [4.0, 0.0]);
    assert_eq!(g.sprites[0].transformed_angle().bits(), 2000 << 16);
}
