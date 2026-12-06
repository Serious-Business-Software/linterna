//! Rotated shapes and sprites on the GPU: a wide quad turned upright and a sprite whose top and
//! bottom halves swap sides under the turn and swap again under flip_y.

use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use game::{Atlas, AtlasRect, AtlasSprite, Color, DrawItem, DrawList, SpriteId, View};
use render::capture::Capturer;
use render::readback::RgbaImage;

static ATLAS: Atlas = Atlas {
    pages: &[include_bytes!("data/transform-atlas.png")],
    rects: &[AtlasRect::new(0, 0, 0, 8, 8)],
    sprites: &[AtlasSprite::new("split", 0, 1)],
};

const SPLIT: SpriteId = SpriteId::new(&ATLAS, 0);

const SIZE: [u32; 2] = [320, 180];

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn view() -> View {
    View {
        center: pos(0, 0),
        half_height: Fx::from_int(9),
    }
}

fn capture(list: &DrawList) -> RgbaImage {
    Capturer::new()
        .expect("gpu")
        .capture(list, &view(), SIZE)
        .unwrap()
}

fn background(p: [u8; 4]) -> bool {
    p[0] < 70 && p[1] < 70 && p[2] < 90
}

fn green(p: [u8; 4]) -> bool {
    p[1] > 140 && p[1] > p[0] + 50 && p[1] > p[2] + 50
}

fn blue(p: [u8; 4]) -> bool {
    p[2] > 150 && p[2] > p[0] + 80
}

#[test]
fn a_quarter_turn_makes_a_wide_rect_stand_upright() {
    let mut list = DrawList::default();
    list.push(
        1,
        false,
        DrawItem::RectEx {
            center: pos(-5, 0),
            half: Vec2Fx::new(Fx::from_int(2), Fx(1 << 15)),
            angle: Angle::QUARTER_TURN,
            scale: Vec2Fx::new(Fx::ONE, Fx::ONE),
            color: Color::Green,
        },
    );
    let image = capture(&list);
    assert!(
        green(image.pixel(110, 75)),
        "upright rect covers a tall column: {:?}",
        image.pixel(110, 75)
    );
    assert!(
        background(image.pixel(95, 90)) && background(image.pixel(125, 90)),
        "the old wide row is clear"
    );
}

#[test]
fn a_quarter_turn_swaps_a_sprites_halves_and_flip_y_swaps_them_back() {
    let sprite = |x: i32, flip_y: bool| DrawItem::SpriteEx {
        center: pos(x, 0),
        half: Vec2Fx::new(Fx::from_int(2), Fx(1 << 15)),
        angle: Angle::QUARTER_TURN,
        scale: Vec2Fx::new(Fx::ONE, Fx::ONE),
        sprite: SPLIT,
        frame: 0,
        flip_x: false,
        flip_y,
        tint: Color::White,
        layer: 0,
    };
    let mut list = DrawList::default();
    list.push(1, false, sprite(5, false));
    list.push(2, false, sprite(11, true));
    let image = capture(&list);
    assert!(
        green(image.pixel(206, 90)) && blue(image.pixel(214, 90)),
        "top half turns to the left: {:?} {:?}",
        image.pixel(206, 90),
        image.pixel(214, 90)
    );
    assert!(
        blue(image.pixel(266, 90)) && green(image.pixel(274, 90)),
        "flip_y puts the top half on the right: {:?} {:?}",
        image.pixel(266, 90),
        image.pixel(274, 90)
    );
}
