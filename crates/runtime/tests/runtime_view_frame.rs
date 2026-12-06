//! The players' shared frame building: world items under the game's view, sprites as atlas instances.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::{Atlas, AtlasRect, AtlasSprite, Color, DrawItem, DrawList, Space, SpriteId, View};
use render::frame::Frame;
use runtime::game_runner::build_view_frame;

static ATLAS: Atlas = Atlas {
    pages: &[],
    rects: &[AtlasRect::new(0, 1, 1, 8, 8)],
    sprites: &[AtlasSprite::new("box", 0, 1)],
};

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

#[test]
fn the_frame_holds_shapes_and_sprites_around_the_view() {
    let sprite = |x: i32| DrawItem::Sprite {
        center: pos(x, 0),
        half: Vec2Fx::new(Fx::ONE, Fx::ONE),
        sprite: SpriteId::new(&ATLAS, 0),
        frame: 0,
        flip_x: false,
        tint: Color::White,
        layer: 0,
    };
    let rect = DrawItem::Rect {
        center: pos(12, 2),
        half: Vec2Fx::new(Fx::ONE, Fx::ONE),
        color: Color::Green,
    };
    let mut prev = DrawList::default();
    prev.push(1, false, sprite(10));
    let mut curr = DrawList::default();
    curr.push(1, false, sprite(14));
    curr.push(2, false, rect);
    curr.push_in(Space::Screen, 3, false, sprite(640));
    let view = View {
        center: pos(10, 0),
        half_height: Fx::from_int(9),
    };
    let mut frame = Frame::default();
    let camera = build_view_frame(&view, &prev, &curr, 0.5, 16.0 / 9.0, &mut frame);
    assert_eq!(camera.center, pos(10, 0));
    assert_eq!(camera.half_extent_units[1], 9.0);
    assert_eq!(frame.sprites.len(), 2);
    assert_eq!(
        frame.sprites[0].pos,
        [2.0, 0.0],
        "halfway from 10 to 14, around 10"
    );
    assert_eq!(
        frame.sprites[1].pos,
        [0.0, 360.0],
        "screen: centre column, top row"
    );
    assert_eq!(frame.shapes.len(), 1);
    assert_eq!(frame.shapes[0].pos, [2.0, 2.0]);
}
