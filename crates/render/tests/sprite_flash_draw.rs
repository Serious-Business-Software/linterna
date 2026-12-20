//! Sprite flashes on the GPU (FX-3): a flashed sprite's colour moves toward the flash colour by the flash's alpha
//! after its tint, in linear light, on the plain and the transformed atlas pipelines; a full white flash turns a red
//! sprite white, a half flash lands on the linear midpoint, transparent texels stay transparent, and a frame
//! without flashes draws exactly as before.

use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use game::{Atlas, AtlasRect, AtlasSprite, Color, DrawItem, DrawList, Rgba, Space, SpriteId, View};
use render::capture::Capturer;
use render::readback::RgbaImage;

/// 320x180 with a half height of 9 units: 10 px per unit, the origin at pixel (160, 90).
const SIZE: [u32; 2] = [320, 180];
const WHITE: Rgba = Rgba::rgb(255, 255, 255);
const GREEN: Rgba = Rgba::rgb(0x3a, 0x7f, 0x20);
const G: [u8; 3] = [0x3a, 0x7f, 0x20];
/// The sRGB of `Color::Black`, the background.
const BLACK: [u8; 3] = [10, 10, 12];

/// An atlas of one 16 by 8 page: `white` is the opaque left half, `clear` the transparent right half.
fn atlas() -> &'static Atlas {
    static ATLAS: std::sync::OnceLock<&'static Atlas> = std::sync::OnceLock::new();
    ATLAS.get_or_init(|| {
        let mut pixels = Vec::new();
        for _ in 0..8 {
            pixels.extend([255; 4].repeat(8));
            pixels.extend([0; 4].repeat(8));
        }
        let page = RgbaImage {
            width: 16,
            height: 8,
            pixels,
        };
        let bytes: &'static [u8] = Box::leak(page.png_bytes().unwrap().into_boxed_slice());
        Box::leak(Box::new(Atlas {
            pages: Box::leak(vec![bytes].into_boxed_slice()),
            rects: Box::leak(
                vec![AtlasRect::new(0, 0, 0, 8, 8), AtlasRect::new(0, 8, 0, 8, 8)]
                    .into_boxed_slice(),
            ),
            sprites: Box::leak(
                vec![
                    AtlasSprite::new("white", 0, 1),
                    AtlasSprite::new("clear", 1, 1),
                ]
                .into_boxed_slice(),
            ),
        }))
    })
}

fn image(name: &str) -> SpriteId {
    atlas().sprite(name).unwrap()
}

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn sprite(x: i32, name: &str, tint: Color) -> DrawItem {
    DrawItem::Sprite {
        center: pos(x, 0),
        half: Vec2Fx::new(Fx::from_int(3), Fx::from_int(3)),
        sprite: image(name),
        frame: 0,
        flip_x: false,
        tint,
        layer: 0,
    }
}

fn sprite_ex(x: i32, name: &str, tint: Color) -> DrawItem {
    DrawItem::SpriteEx {
        center: pos(x, 0),
        half: Vec2Fx::new(Fx::from_int(3), Fx::from_int(3)),
        sprite: image(name),
        frame: 0,
        flip_x: false,
        flip_y: false,
        angle: Angle::from_degrees(30),
        scale: Vec2Fx::new(Fx::ONE, Fx::ONE),
        tint,
        layer: 0,
    }
}

fn capture(list: &DrawList) -> RgbaImage {
    let view = View {
        center: pos(0, 0),
        half_height: Fx::from_int(9),
    };
    let black = render::pipeline::clear_color(Some(Color::Black));
    let mut capturer = Capturer::new().expect("gpu");
    capturer.capture_clear(list, &view, SIZE, black).unwrap()
}

fn to_srgb(l: f64) -> u8 {
    let s = if l <= 0.0031308 {
        l * 12.92
    } else {
        1.055 * l.powf(1.0 / 2.4) - 0.055
    };
    (s.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn lin(b: u8) -> f64 {
    let s = f64::from(b) / 255.0;
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

fn near(p: [u8; 4], want: [u8; 3]) -> bool {
    (0..3).all(|i| p[i].abs_diff(want[i]) <= 3)
}

fn flashed(list: &mut DrawList, id: u32, item: DrawItem, flash: Rgba) {
    list.push_flashed(Space::World, id, false, item, flash);
}

#[test]
fn a_full_white_flash_turns_a_red_sprite_white_on_both_pipelines() {
    let mut list = DrawList::default();
    flashed(&mut list, 1, sprite(-6, "white", Color::Red), WHITE);
    flashed(&mut list, 2, sprite_ex(6, "white", Color::Red), WHITE);
    let image = capture(&list);
    let (plain, turned) = (image.pixel(100, 90), image.pixel(220, 90));
    assert!(near(plain, [255; 3]), "plain: {plain:?}");
    assert!(near(turned, [255; 3]), "transformed: {turned:?}");
}

#[test]
fn a_half_flash_lands_on_the_linear_midpoint_after_the_tint() {
    let mut list = DrawList::default();
    let flash = WHITE.with_alpha(128);
    flashed(&mut list, 1, sprite(-6, "white", Color::Rgba(GREEN)), flash);
    flashed(
        &mut list,
        2,
        sprite_ex(6, "white", Color::Rgba(GREEN)),
        flash,
    );
    let image = capture(&list);
    let a = 128.0 / 255.0;
    let want: [u8; 3] = std::array::from_fn(|i| to_srgb(lin(G[i]) * (1.0 - a) + a));
    let (plain, turned) = (image.pixel(100, 90), image.pixel(220, 90));
    assert!(near(plain, want), "plain: {plain:?}, want {want:?}");
    assert!(near(turned, want), "transformed: {turned:?}, want {want:?}");
}

#[test]
fn a_flash_keeps_transparent_texels_transparent() {
    let mut list = DrawList::default();
    flashed(&mut list, 1, sprite(-6, "clear", Color::White), WHITE);
    flashed(&mut list, 2, sprite_ex(6, "clear", Color::White), WHITE);
    let image = capture(&list);
    let (plain, turned) = (image.pixel(100, 90), image.pixel(220, 90));
    assert!(near(plain, BLACK), "plain: {plain:?}");
    assert!(near(turned, BLACK), "transformed: {turned:?}");
}

#[test]
fn only_the_flashed_sprite_changes_and_an_unflashed_frame_draws_as_before() {
    let mut plain = DrawList::default();
    plain.push(1, false, sprite(-6, "white", Color::Red));
    plain.push(2, false, sprite_ex(6, "white", Color::Rgba(GREEN)));
    let before = capture(&plain);
    let mut zero = DrawList::default();
    flashed(
        &mut zero,
        1,
        sprite(-6, "white", Color::Red),
        WHITE.with_alpha(0),
    );
    flashed(
        &mut zero,
        2,
        sprite_ex(6, "white", Color::Rgba(GREEN)),
        WHITE.with_alpha(0),
    );
    assert_eq!(capture(&zero).pixels, before.pixels);
    let mut one = DrawList::default();
    one.push(1, false, sprite(-6, "white", Color::Red));
    flashed(
        &mut one,
        2,
        sprite_ex(6, "white", Color::Rgba(GREEN)),
        WHITE,
    );
    let after = capture(&one);
    assert_eq!(after.pixel(100, 90), before.pixel(100, 90));
    assert!(
        near(after.pixel(220, 90), [255; 3]),
        "{:?}",
        after.pixel(220, 90)
    );
    assert!(
        near(before.pixel(220, 90), G),
        "{:?}",
        before.pixel(220, 90)
    );
}
