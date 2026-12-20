//! CL contract test 4 (with the sprite case of test 17): a sprite tinted `Color::Rgba` draws in that colour on the
//! plain and the transformed atlas pipelines, its alpha blending in linear light; palette tints keep their exact
//! instances with all-zero colour words; and a palette frame after a custom one draws as a fresh renderer draws it.
//! `#3a7f20` is far from every palette entry, so the nearest-palette fallback of the parent cannot pass.

use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use game::{Atlas, AtlasRect, AtlasSprite, Color, DrawItem, DrawList, Rgba, SpriteId, View};
use render::capture::Capturer;
use render::draw_list::camera_for_view;
use render::frame::{Frame, build_frame};
use render::readback::RgbaImage;

/// 320x180 with a half height of 9 units: 10 px per unit, the origin at pixel (160, 90).
const SIZE: [u32; 2] = [320, 180];
const GREEN: Rgba = Rgba::rgb(0x3a, 0x7f, 0x20);
const G: [u8; 3] = [0x3a, 0x7f, 0x20];
/// The sRGB of `Color::Black`, the background.
const BLACK: [u8; 3] = [10, 10, 12];

/// One white 8 by 8 sprite, in an atlas of its own made once (a frame draws sprites of one atlas).
fn white() -> SpriteId {
    static WHITE: std::sync::OnceLock<SpriteId> = std::sync::OnceLock::new();
    *WHITE.get_or_init(|| {
        let page = RgbaImage {
            width: 8,
            height: 8,
            pixels: [255; 4].repeat(64),
        };
        let bytes: &'static [u8] = Box::leak(page.png_bytes().unwrap().into_boxed_slice());
        let atlas: &'static Atlas = Box::leak(Box::new(Atlas {
            pages: Box::leak(vec![bytes].into_boxed_slice()),
            rects: Box::leak(vec![AtlasRect::new(0, 0, 0, 8, 8)].into_boxed_slice()),
            sprites: Box::leak(vec![AtlasSprite::new("white", 0, 1)].into_boxed_slice()),
        }));
        atlas.sprite("white").unwrap()
    })
}

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn sprite(x: i32, tint: Color) -> DrawItem {
    DrawItem::Sprite {
        center: pos(x, 0),
        half: Vec2Fx::new(Fx::from_int(3), Fx::from_int(3)),
        sprite: white(),
        frame: 0,
        flip_x: false,
        tint,
        layer: 0,
    }
}

fn sprite_ex(x: i32, tint: Color) -> DrawItem {
    DrawItem::SpriteEx {
        center: pos(x, 0),
        half: Vec2Fx::new(Fx::from_int(3), Fx::from_int(3)),
        sprite: white(),
        frame: 0,
        flip_x: false,
        flip_y: false,
        angle: Angle::from_degrees(30),
        scale: Vec2Fx::new(Fx::ONE, Fx::ONE),
        tint,
        layer: 0,
    }
}

fn view() -> View {
    View {
        center: pos(0, 0),
        half_height: Fx::from_int(9),
    }
}

fn capture_on(capturer: &mut Capturer, list: &DrawList) -> RgbaImage {
    // The linear clear of `Color::Black`.
    let black = render::pipeline::clear_color(Some(Color::Black));
    capturer.capture_clear(list, &view(), SIZE, black).unwrap()
}

fn capture(list: &DrawList) -> RgbaImage {
    capture_on(&mut Capturer::new().expect("gpu"), list)
}

fn frame_of(list: &DrawList) -> Frame {
    let mut frame = Frame::default();
    build_frame(
        list,
        list,
        1.0,
        &camera_for_view(&view(), 16.0 / 9.0),
        &mut frame,
    );
    frame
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

#[test]
fn a_custom_tint_draws_its_colour_on_the_plain_and_transformed_pipelines() {
    let mut list = DrawList::default();
    list.push(1, false, sprite(-6, Color::Rgba(GREEN)));
    list.push(2, false, sprite_ex(6, Color::Rgba(GREEN)));
    let image = capture(&list);
    assert!(
        near(image.pixel(100, 90), G),
        "plain: {:?}",
        image.pixel(100, 90)
    );
    assert!(
        near(image.pixel(220, 90), G),
        "transformed: {:?}",
        image.pixel(220, 90)
    );
}

#[test]
fn half_alpha_blends_to_the_midpoint_in_linear_light() {
    let mut list = DrawList::default();
    list.push(1, false, sprite(-6, Color::Rgba(GREEN.with_alpha(128))));
    list.push(2, false, sprite_ex(6, Color::Rgba(GREEN.with_alpha(128))));
    let image = capture(&list);
    let a = 128.0 / 255.0;
    let want: [u8; 3] = std::array::from_fn(|i| to_srgb(lin(G[i]) * a + lin(BLACK[i]) * (1.0 - a)));
    assert!(
        near(image.pixel(100, 90), want),
        "plain: {:?}, want {want:?}",
        image.pixel(100, 90)
    );
    assert!(
        near(image.pixel(220, 90), want),
        "transformed: {:?}",
        image.pixel(220, 90)
    );
}

#[test]
fn an_invisible_custom_tint_draws_nothing() {
    let mut list = DrawList::default();
    list.push(1, false, sprite(-6, Color::Rgba(GREEN.with_alpha(0))));
    list.push(2, false, sprite_ex(6, Color::Rgba(GREEN.with_alpha(0))));
    let frame = frame_of(&list);
    assert!(frame.sprites.is_empty());
    let image = capture(&list);
    assert!(near(image.pixel(100, 90), BLACK) && near(image.pixel(220, 90), BLACK));
}

#[test]
fn palette_tints_keep_their_instances_and_have_no_colour_words() {
    let mut list = DrawList::default();
    list.push(1, false, sprite(-6, Color::Red));
    list.push(2, false, sprite_ex(6, Color::Yellow));
    let frame = frame_of(&list);
    let tint = |s: &render::frame::AtlasInstance| s.packed >> 8 & 0xf;
    let index = |c: Color| u32::from(c.palette_index().unwrap());
    let tints: Vec<u32> = frame.sprites.iter().map(tint).collect();
    assert_eq!(tints, [index(Color::Red), index(Color::Yellow)]);
    assert!(
        frame.sprite_colors.iter().all(|&w| w == 0),
        "{:?}",
        frame.sprite_colors
    );
}

#[test]
fn a_custom_tint_packs_white_and_its_colour_word() {
    let mut list = DrawList::default();
    list.push(1, false, sprite(-6, Color::Red));
    list.push(2, false, sprite_ex(6, Color::Rgba(GREEN)));
    let frame = frame_of(&list);
    let tints: Vec<u32> = frame.sprites.iter().map(|s| s.packed >> 8 & 0xf).collect();
    assert_eq!(tints, [u32::from(Color::Red.palette_index().unwrap()), 1]);
    let words: Vec<u32> = (0..2)
        .map(|i| frame.sprite_colors.get(i).copied().unwrap_or(0))
        .collect();
    assert_eq!(words, [0, GREEN.packed()]);
}

#[test]
fn a_palette_frame_after_a_custom_one_draws_as_a_fresh_renderer_draws_it() {
    let mut custom = DrawList::default();
    custom.push(1, false, sprite(-6, Color::Rgba(GREEN)));
    custom.push(2, false, sprite_ex(6, Color::Rgba(GREEN.with_alpha(90))));
    let mut palette = DrawList::default();
    palette.push(1, false, sprite(-6, Color::Red));
    palette.push(2, false, sprite_ex(6, Color::Yellow));
    let mut reused = Capturer::new().expect("gpu");
    capture_on(&mut reused, &custom);
    let after = capture_on(&mut reused, &palette);
    assert_eq!(after.pixels, capture(&palette).pixels);
}
