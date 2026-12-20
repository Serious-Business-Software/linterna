//! Building a frame: items sort by space, then layer, then list order into batches; screen items use the fixed
//! virtual screen; sprites become atlas instances.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::{Atlas, AtlasRect, AtlasSprite, Color, DrawItem, DrawList, Space, SpriteId, View};
use render::draw_list::{build_draw_list, camera_for_view};
use render::frame::{Batch, Frame, Pipe, build_frame, letterbox, screen_camera};

static ATLAS: Atlas = Atlas {
    pages: &[],
    rects: &[
        AtlasRect::new(0, 1, 1, 8, 6),
        AtlasRect::new(0, 10, 1, 4, 4),
        AtlasRect::new(1, 20, 30, 4, 4),
    ],
    sprites: &[
        AtlasSprite::new("box", 0, 1),
        AtlasSprite::new("walk", 1, 2),
    ],
};

static OTHER: Atlas = Atlas {
    pages: &[],
    rects: &[AtlasRect::new(0, 1, 1, 8, 6)],
    sprites: &[AtlasSprite::new("box", 0, 1)],
};

const BOX: SpriteId = SpriteId::new(&ATLAS, 0);
const WALK: SpriteId = SpriteId::new(&ATLAS, 1);

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn sprite(at: WorldPos, layer: i8, sprite: SpriteId) -> DrawItem {
    DrawItem::Sprite {
        center: at,
        half: Vec2Fx::new(Fx::ONE, Fx::ONE),
        sprite,
        frame: 0,
        flip_x: false,
        tint: Color::White,
        layer,
    }
}

fn rect(x: i32) -> DrawItem {
    DrawItem::Rect {
        center: pos(x, 0),
        half: Vec2Fx::new(Fx::ONE, Fx::ONE),
        color: Color::Green,
    }
}

fn build_at(prev: &DrawList, curr: &DrawList, t: f32, center: WorldPos) -> Frame {
    let view = View {
        center,
        half_height: Fx::from_int(9),
    };
    let camera = camera_for_view(&view, 16.0 / 9.0);
    let mut frame = Frame::default();
    build_frame(prev, curr, t, &camera, &mut frame);
    frame
}

fn build(curr: &DrawList) -> Frame {
    build_at(&DrawList::default(), curr, 1.0, pos(0, 0))
}

fn batch(space: Space, pipe: Pipe, range: std::ops::Range<u32>) -> Batch {
    Batch { space, pipe, range }
}

#[test]
fn items_sort_by_space_then_layer_then_list_order() {
    let mut list = DrawList::default();
    list.push(1, false, rect(-4));
    list.push_in(Space::Screen, 2, false, sprite(pos(100, 100), -5, BOX));
    list.push(3, false, sprite(pos(2, 0), 1, BOX));
    list.push(4, false, sprite(pos(3, 0), -1, BOX));
    list.push(5, false, rect(4));
    list.push(6, false, sprite(pos(5, 0), 1, BOX));
    let f = build(&list);
    assert_eq!(
        f.batches,
        [
            batch(Space::World, Pipe::Atlas, 0..1),
            batch(Space::World, Pipe::Shapes, 0..2),
            batch(Space::World, Pipe::Atlas, 1..3),
            batch(Space::Screen, Pipe::Atlas, 3..4),
        ]
    );
    let xs: Vec<f32> = f.sprites.iter().map(|s| s.pos[0]).collect();
    assert_eq!(xs, [3.0, 2.0, 5.0, 100.0 - 640.0]);
    let shape_xs: Vec<f32> = f.shapes.iter().map(|s| s.pos[0]).collect();
    assert_eq!(shape_xs, [-4.0, 4.0]);
}

#[test]
fn a_screen_item_ignores_the_camera_and_y_points_down() {
    let cam = screen_camera();
    assert_eq!(cam.half_extent_units, [640.0, 360.0]);
    let mut list = DrawList::default();
    list.push_in(Space::Screen, 7, false, sprite(pos(300, 200), 0, BOX));
    list.push_in(Space::Screen, 8, false, sprite(pos(640, 360), 0, BOX));
    let far = pos(5000, -3000);
    let f = build_at(&DrawList::default(), &list, 1.0, far);
    assert_eq!(f.sprites[0].pos, [300.0 - 640.0, 360.0 - 200.0]);
    assert_eq!(f.sprites[1].pos, [0.0, 0.0]);

    let mut prev = DrawList::default();
    prev.push_in(Space::Screen, 7, false, sprite(pos(100, 200), 0, BOX));
    let f = build_at(&prev, &list, 0.5, far);
    assert_eq!(f.sprites[0].pos, [200.0 - 640.0, 160.0], "interpolates");
    let mut world = DrawList::default();
    world.push(7, false, sprite(pos(100, 200), 0, BOX));
    let f = build_at(&world, &list, 0.5, far);
    assert_eq!(f.sprites[0].pos[0], 300.0 - 640.0, "not from another space");
}

#[test]
fn sprites_carry_rect_flip_tint_and_wrapped_frame() {
    let mut list = DrawList::default();
    let item = DrawItem::Sprite {
        center: pos(1, 2),
        half: Vec2Fx::new(Fx(3 << 15), Fx(1 << 15)),
        sprite: WALK,
        frame: 3,
        flip_x: true,
        tint: Color::Red,
        layer: 0,
    };
    list.push(1, false, item);
    let f = build(&list);
    assert!(std::ptr::eq(f.atlas.unwrap(), &ATLAS));
    let s = f.sprites[0];
    assert_eq!(s.pos, [1.0, 2.0]);
    assert_eq!(s.half, [1.5, 0.5]);
    assert_eq!(
        s.rect,
        [20 | 30 << 16, 4 | 4 << 16],
        "frame 3 of 2 is frame 1"
    );
    assert_eq!(
        s.packed,
        1 | (u32::from(Color::Red.palette_index().unwrap())) << 8 | 1 << 16
    );
    assert_eq!(std::mem::size_of_val(&s), 28);
}

#[test]
fn clear_tints_broken_ids_and_offscreen_sprites_are_skipped() {
    let mut list = DrawList::default();
    let mut hidden = sprite(pos(0, 0), 0, BOX);
    if let DrawItem::Sprite { tint, .. } = &mut hidden {
        *tint = Color::Clear;
    }
    list.push(1, false, hidden);
    list.push(2, false, sprite(pos(0, 0), 0, SpriteId::new(&ATLAS, 9)));
    list.push(3, false, sprite(pos(500, 0), 0, BOX));
    list.push(4, false, sprite(pos(-2, 0), 0, BOX));
    let f = build(&list);
    assert_eq!(f.sprites.len(), 1);
    assert_eq!(f.sprites[0].pos, [-2.0, 0.0]);
    assert_eq!(f.batches, [batch(Space::World, Pipe::Atlas, 0..1)]);
    assert!(build(&DrawList::default()).atlas.is_none());
}

#[test]
fn a_second_atlas_in_one_frame_is_skipped() {
    let mut list = DrawList::default();
    list.push(1, false, sprite(pos(0, 0), 0, SpriteId::new(&OTHER, 0)));
    list.push(2, false, sprite(pos(1, 0), 0, BOX));
    let f = build(&list);
    assert!(std::ptr::eq(f.atlas.unwrap(), &OTHER));
    assert_eq!(f.sprites.len(), 1);
    assert_eq!(f.sprites[0].pos, [0.0, 0.0]);
}

#[test]
fn the_letterbox_is_the_largest_centred_16_by_9_box() {
    assert_eq!(letterbox([1280, 720]), [0, 0, 1280, 720]);
    assert_eq!(letterbox([1920, 1080]), [0, 0, 1920, 1080]);
    assert_eq!(letterbox([1000, 1000]), [0, 219, 1000, 562]);
    assert_eq!(letterbox([2000, 720]), [360, 0, 1280, 720]);
}

#[test]
fn shape_lists_build_the_same_instances_as_before() {
    let mut list = DrawList::default();
    list.push(1, false, rect(-3));
    let circle = DrawItem::Circle {
        center: pos(2, 1),
        radius: Fx::ONE,
        color: Color::Red,
    };
    list.push(2, false, circle);
    let number = DrawItem::Number {
        pos: pos(0, 3),
        value: 407,
        digit_height: Fx::ONE,
        color: Color::White,
    };
    list.push(3, false, number);
    let f = build(&list);
    assert_eq!(f.shapes.len(), 5);
    assert_eq!(f.batches, [batch(Space::World, Pipe::Shapes, 0..5)]);
    assert!(f.sprites.is_empty() && f.atlas.is_none());
    let camera = camera_for_view(
        &View {
            center: pos(0, 0),
            half_height: Fx::from_int(9),
        },
        16.0 / 9.0,
    );
    let mut old = Vec::new();
    build_draw_list(&DrawList::default(), &list, 1.0, &camera, &mut old);
    assert_eq!(old, f.shapes);
}
