//! Atlas sprites on the GPU: premultiplied alpha, flips, layers and tints, and a golden capture
//! that desktop (Metal) and the Linux gate (lavapipe) must both match within 3 per channel.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::{Atlas, AtlasRect, AtlasSprite, Color, DrawItem, DrawList, Space, SpriteId, View};
use render::atlas::decode_pages;
use render::capture::Capturer;
use render::readback::RgbaImage;

/// A 32x16 page: `box` opaque red, `half` white at alpha 128, `arrow` blue on its left half only, and `walk` with a
/// green frame and a yellow checker frame (half its texels at alpha 96).
static ATLAS: Atlas = Atlas {
    pages: &[include_bytes!("data/sprite-atlas.png")],
    rects: &[
        AtlasRect::new(0, 1, 1, 6, 6),
        AtlasRect::new(0, 8, 1, 6, 6),
        AtlasRect::new(0, 15, 1, 6, 6),
        AtlasRect::new(0, 22, 1, 6, 6),
        AtlasRect::new(0, 1, 8, 6, 6),
    ],
    sprites: &[
        AtlasSprite::new("box", 0, 1),
        AtlasSprite::new("half", 1, 1),
        AtlasSprite::new("arrow", 2, 1),
        AtlasSprite::new("walk", 3, 2),
    ],
};

const BOX: SpriteId = SpriteId::new(&ATLAS, 0);
const HALF: SpriteId = SpriteId::new(&ATLAS, 1);
const ARROW: SpriteId = SpriteId::new(&ATLAS, 2);
const WALK: SpriteId = SpriteId::new(&ATLAS, 3);

/// 320x180 with a half height of 9 units: 10 px per unit, the origin at pixel (160, 90).
const SIZE: [u32; 2] = [320, 180];

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn view(center: WorldPos) -> View {
    View {
        center,
        half_height: Fx::from_int(9),
    }
}

/// A sprite `half` units (in eighths) on each side.
fn sprite(at: WorldPos, half8: i32, id: SpriteId, layer: i8) -> DrawItem {
    DrawItem::Sprite {
        center: at,
        half: Vec2Fx::new(Fx(half8 << 13), Fx(half8 << 13)),
        sprite: id,
        frame: 0,
        flip_x: false,
        tint: Color::White,
        layer,
    }
}

fn with(item: DrawItem, f: impl FnOnce(&mut u16, &mut bool, &mut Color)) -> DrawItem {
    let mut item = item;
    if let DrawItem::Sprite {
        frame,
        flip_x,
        tint,
        ..
    } = &mut item
    {
        f(frame, flip_x, tint);
    }
    item
}

fn capture(list: &DrawList, center: WorldPos, size: [u32; 2]) -> RgbaImage {
    Capturer::new()
        .expect("gpu")
        .capture(list, &view(center), size)
        .unwrap()
}

fn to_linear(b: u8) -> f64 {
    let s = f64::from(b) / 255.0;
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

fn to_srgb(l: f64) -> u8 {
    let s = if l <= 0.0031308 {
        l * 12.92
    } else {
        1.055 * l.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).round() as u8
}

fn near(a: [u8; 4], b: [u8; 4], tol: u8) -> bool {
    (0..3).all(|i| a[i].abs_diff(b[i]) <= tol)
}

fn is_background(p: [u8; 4]) -> bool {
    p[0] < 70 && p[1] < 70 && p[2] < 90
}

#[test]
fn the_test_page_decodes() {
    let pages = decode_pages(&ATLAS).unwrap();
    assert_eq!(pages.len(), 1);
    assert_eq!(pages[0].size, [32, 16]);
    assert_eq!(pages[0].rgba[(32 + 1) * 4..][..4], [230, 40, 40, 255]);
}

#[test]
fn half_alpha_blends_over_what_is_below() {
    let mut list = DrawList::default();
    list.push(1, false, sprite(pos(0, 0), 12, BOX, 0));
    list.push(2, false, sprite(pos(0, 0), 12, HALF, 1));
    let image = capture(&list, pos(0, 0), SIZE);
    let a = 128.0 / 255.0;
    let red = [230u8, 40, 40];
    let expect = red.map(|c| to_srgb(to_linear(c) * (1.0 - a) + a));
    let got = image.pixel(160, 90);
    assert!(
        near(got, [expect[0], expect[1], expect[2], 255], 3),
        "{got:?} vs {expect:?}"
    );
    assert!(is_background(image.pixel(100, 90)));
}

#[test]
fn flip_x_mirrors_the_image() {
    let arrow = sprite(pos(0, 0), 12, ARROW, 0);
    let mut plain = DrawList::default();
    plain.push(1, false, arrow.clone());
    let mut flipped = DrawList::default();
    flipped.push(1, false, with(arrow, |_, f, _| *f = true));
    // The quad spans pixels 145..175: the blue half is 145..160 unflipped and 160..175 flipped.
    let a = capture(&plain, pos(0, 0), SIZE);
    let b = capture(&flipped, pos(0, 0), SIZE);
    let blue = |p: [u8; 4]| p[2] > 150 && p[0] < 100;
    assert!(blue(a.pixel(150, 90)) && is_background(a.pixel(170, 90)));
    assert!(blue(b.pixel(170, 90)) && is_background(b.pixel(150, 90)));
}

#[test]
fn the_higher_layer_wins_even_when_listed_first_and_tint_multiplies() {
    let mut list = DrawList::default();
    list.push(1, false, sprite(pos(0, 0), 12, BOX, 2));
    list.push(2, false, sprite(pos(0, 0), 12, WALK, 1));
    let tinted = with(sprite(pos(5, 0), 12, WALK, 0), |_, _, t| *t = Color::Blue);
    list.push(3, false, tinted);
    let image = capture(&list, pos(0, 0), SIZE);
    let top = image.pixel(160, 90);
    assert!(top[0] > 200 && top[1] < 80, "red on top: {top:?}");
    // Green (40, 200, 60) times blue (70, 110, 235) in linear light.
    let green = [40u8, 200, 60];
    let blue = [70u8, 110, 235];
    let expect: Vec<u8> = (0..3)
        .map(|i| to_srgb(to_linear(green[i]) * to_linear(blue[i])))
        .collect();
    let got = image.pixel(210, 90);
    assert!(
        near(got, [expect[0], expect[1], expect[2], 255], 3),
        "{got:?} vs {expect:?}"
    );
}

/// A scene with every feature: tiles, a tinted animation frame, flips, half alpha over a shape, a negative layer and
/// a screen item.
fn scene() -> DrawList {
    let mut list = DrawList::default();
    let mut id = 0;
    let mut push = |list: &mut DrawList, space: Space, item: DrawItem| {
        id += 1;
        list.push_in(space, id, false, item);
    };
    for x in -6..=6 {
        push(&mut list, Space::World, sprite(pos(x * 2, -6), 8, BOX, -1));
    }
    let rect = DrawItem::Rect {
        center: pos(-8, 2),
        half: Vec2Fx::new(Fx::from_int(3), Fx::ONE),
        color: Color::Cyan,
    };
    push(&mut list, Space::World, rect);
    push(&mut list, Space::World, sprite(pos(-8, 2), 16, HALF, 1));
    let walk = with(sprite(pos(0, 0), 20, WALK, 0), |f, _, t| {
        *f = 3;
        *t = Color::Pink;
    });
    push(&mut list, Space::World, walk);
    for (x, flip) in [(6, false), (10, true)] {
        let arrow = with(sprite(pos(x, 3), 12, ARROW, 0), |_, f, _| *f = flip);
        push(&mut list, Space::World, arrow);
    }
    let hud = with(sprite(pos(1180, 80), 8 * 48, WALK, 2), |_, _, t| {
        *t = Color::Yellow
    });
    push(&mut list, Space::Screen, hud);
    list
}

#[test]
fn the_sprite_scene_matches_the_golden_capture() {
    let image = capture(&scene(), pos(0, 0), SIZE);
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let actual = root.join("../../target/sprite-scene-actual.png");
    image.write_png(&actual).unwrap();
    let golden = std::fs::read(root.join("tests/data/sprite-scene.png")).unwrap();
    let mut reader = png::Decoder::new(golden.as_slice()).read_info().unwrap();
    let mut px = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut px).unwrap();
    assert_eq!([info.width, info.height], SIZE);
    let off = image
        .pixels
        .chunks(4)
        .zip(px.chunks(4))
        .filter(|(a, b)| (0..4).any(|i| a[i].abs_diff(b[i]) > 3))
        .count();
    assert_eq!(
        off,
        0,
        "pixels off by more than 3; see {}",
        actual.display()
    );
}
