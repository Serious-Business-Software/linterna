//! CL contract test 15: reading the normal buffer back (`Capturer::capture_normals`), a normal-mapped sprite writes
//! its texels' normals, encoded as `round(n * 127) + 128` with 255 for mapped and full coverage, turned by `flip_x`,
//! `flip_y` and a 90 degree `SpriteEx`; an unmapped sprite, a fill and a glyph over it write flat with mapped 0
//! inside their alpha; an item drawn with `Add` writes nothing; and nothing is written outside every item.

use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use game::render::RenderPlan;
use game::text::{Align, FontId};
use game::{
    Atlas, AtlasRect, AtlasSprite, BlendMode, Color, DrawItem, DrawList, FillShape, Rgba, Space,
    SpriteId, View,
};
use render::capture::Capturer;
use render::compose::GameFrame;
use render::readback::RgbaImage;

/// One unit per pixel, the origin at pixel (160, 90), y up.
const SIZE: [u32; 2] = [320, 180];
/// The normal map's left texel columns, then its right ones.
const A: [u8; 3] = [200, 90, 200];
const B: [u8; 3] = [60, 170, 220];

fn leak<T>(v: Vec<T>) -> &'static [T] {
    Box::leak(v.into_boxed_slice())
}

/// `hero` (4x4 opaque white) with a normal map of columns `A A B B`, and `plain` (the same pixels) without one.
fn atlas() -> &'static Atlas {
    static ATLAS: std::sync::OnceLock<&'static Atlas> = std::sync::OnceLock::new();
    ATLAS.get_or_init(|| {
        let mut pixels = Vec::new();
        for _ in 0..4 {
            pixels.extend([255; 16]);
            for c in [A, A, B, B] {
                pixels.extend([c[0], c[1], c[2], 255]);
            }
        }
        let page = RgbaImage {
            width: 8,
            height: 4,
            pixels,
        };
        let bytes: &'static [u8] = Box::leak(page.png_bytes().unwrap().into_boxed_slice());
        Box::leak(Box::new(Atlas {
            pages: leak(vec![bytes]),
            rects: leak(vec![
                AtlasRect::new(0, 0, 0, 4, 4),
                AtlasRect::new(0, 4, 0, 4, 4),
                AtlasRect::new(0, 0, 0, 4, 4),
            ]),
            sprites: leak(vec![
                AtlasSprite::new("hero", 0, 1),
                AtlasSprite::new("hero#normal", 1, 1),
                AtlasSprite::new("plain", 2, 1),
            ]),
        }))
    })
}

fn hero() -> SpriteId {
    atlas().sprite("hero").unwrap()
}

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn sprite(x: i32, half: i32, sprite: SpriteId, flip_x: bool) -> DrawItem {
    DrawItem::Sprite {
        center: pos(x, 0),
        half: Vec2Fx::new(Fx::from_int(half), Fx::from_int(half)),
        sprite,
        frame: 0,
        flip_x,
        tint: Color::White,
        layer: 0,
    }
}

fn sprite_ex(x: i32, flip_y: bool, degrees: i32) -> DrawItem {
    DrawItem::SpriteEx {
        center: pos(x, 0),
        half: Vec2Fx::new(Fx::from_int(20), Fx::from_int(20)),
        sprite: hero(),
        frame: 0,
        flip_x: false,
        flip_y,
        angle: Angle::from_degrees(degrees),
        scale: Vec2Fx::new(Fx::ONE, Fx::ONE),
        tint: Color::White,
        layer: 0,
    }
}

/// The normal buffer of `items` drawn in order, with one light, at ambient 40.
fn normals(items: Vec<(DrawItem, BlendMode)>) -> RgbaImage {
    let mut list = DrawList::default();
    for (n, (item, blend)) in items.into_iter().enumerate() {
        list.push_blended(Space::World, n as u32 + 1, false, item, blend);
    }
    let light = DrawItem::Light {
        center: pos(0, 0),
        radius: Fx::from_int(100),
        color: Color::White,
        intensity: 255,
    };
    list.push(99, false, light);
    let view = View {
        center: pos(0, 0),
        half_height: Fx::from_int(90),
    };
    let plan = RenderPlan::default();
    let frame = GameFrame::still(&list, &plan, view, Some(Color::Black), 40, 0, 60);
    Capturer::new()
        .expect("gpu")
        .capture_normals(&frame, SIZE)
        .unwrap()
}

/// A texel's world normal (rule 7): each byte decoded as `clamp((v - 128) / 127, -1, 1)`, near-zero snapped,
/// normalized.
fn decode(c: [u8; 3]) -> [f64; 3] {
    let v = c.map(|b| {
        let v = ((f64::from(b) - 128.0) / 127.0).clamp(-1.0, 1.0);
        if v.abs() < 1.0 / 254.0 { 0.0 } else { v }
    });
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    v.map(|x| x / len)
}

/// The stored bytes of a mapped, fully covering normal `[nx, ny]` (rule 13).
fn stored([x, y]: [f64; 2]) -> [u8; 4] {
    let enc = |v: f64| ((v * 127.0).round() + 128.0) as u8;
    [enc(x), enc(y), 255, 255]
}

fn check(image: &RgbaImage, [x, y]: [u32; 2], want: [u8; 4], what: &str) {
    let p = image.pixel(x, y);
    let close = (0..4).all(|i| p[i].abs_diff(want[i]) <= 1);
    assert!(close, "{what} at ({x}, {y}): {p:?}, want {want:?}");
}

#[test]
fn a_mapped_sprite_writes_its_normals_turned_by_its_flips() {
    let image = normals(vec![
        (sprite(-60, 20, hero(), false), BlendMode::Alpha),
        (sprite(0, 20, hero(), true), BlendMode::Alpha),
        (sprite_ex(60, true, 0), BlendMode::Alpha),
    ]);
    let ([ax, ay, _], [bx, by, _]) = (decode(A), decode(B));
    check(&image, [85, 90], stored([ax, ay]), "plain left");
    check(&image, [115, 90], stored([bx, by]), "plain right");
    check(&image, [145, 90], stored([-bx, by]), "flip_x left");
    check(&image, [175, 90], stored([-ax, ay]), "flip_x right");
    check(&image, [205, 90], stored([ax, -ay]), "flip_y left");
    check(&image, [235, 90], stored([bx, -by]), "flip_y right");
    check(&image, [20, 20], [128, 128, 0, 0], "outside");
}

#[test]
fn a_quarter_turn_turns_the_normals() {
    let image = normals(vec![(sprite_ex(0, false, 90), BlendMode::Alpha)]);
    let ([ax, ay, _], [bx, by, _]) = (decode(A), decode(B));
    // The sprite's left columns turn to its bottom, and each normal turns with them.
    check(&image, [160, 105], stored([-ay, ax]), "bottom");
    check(&image, [160, 75], stored([-by, bx]), "top");
}

#[test]
fn unmapped_items_over_a_mapped_sprite_write_flat() {
    let plain = atlas().sprite("plain").unwrap();
    let fill = DrawItem::Fill {
        center: pos(-50, -12),
        half: Vec2Fx::new(Fx::from_int(4), Fx::from_int(4)),
        shape: FillShape::Rect,
        color: Rgba::rgb(10, 200, 30),
        layer: 0,
    };
    let image = normals(vec![
        (sprite(-60, 20, hero(), false), BlendMode::Alpha),
        (sprite(-60, 5, plain, false), BlendMode::Alpha),
        (fill, BlendMode::Alpha),
    ]);
    check(&image, [100, 90], [128, 128, 0, 255], "plain sprite");
    check(&image, [110, 102], [128, 128, 0, 255], "fill");
    let [ax, ay, _] = decode(A);
    check(&image, [85, 90], stored([ax, ay]), "uncovered");
}

#[test]
fn glyphs_over_a_mapped_sprite_write_flat_inside_their_alpha() {
    let text = DrawItem::Text {
        pos: pos(-75, 15),
        text: "HH".to_string(),
        font: FontId::DEFAULT,
        px: 24,
        color: Color::White,
        align: Align::Left,
        max_width: None,
        layer: 0,
    };
    let image = normals(vec![
        (sprite(-60, 20, hero(), false), BlendMode::Alpha),
        (text, BlendMode::Alpha),
    ]);
    let mut flat = 0;
    for y in 70..110 {
        for x in 40..80 {
            let p = image.pixel(x + 40, y);
            if p[3] == 255 && p[2] == 0 {
                assert_eq!(&p[..2], [128, 128], "({}, {y})", x + 40);
                flat += 1;
            }
        }
    }
    assert!(flat >= 20, "{flat} flat glyph pixels");
    let [bx, by, _] = decode(B);
    check(&image, [118, 108], stored([bx, by]), "below the text");
}

#[test]
fn an_added_item_writes_nothing() {
    let plain = atlas().sprite("plain").unwrap();
    let image = normals(vec![
        (sprite(-60, 20, hero(), false), BlendMode::Alpha),
        (sprite(-60, 20, plain, false), BlendMode::Add),
    ]);
    let ([ax, ay, _], [bx, by, _]) = (decode(A), decode(B));
    check(&image, [85, 90], stored([ax, ay]), "left");
    check(&image, [115, 90], stored([bx, by]), "right");
}
