//! CL contract test 3 (with the light case of test 17): a light in `Color::Rgba` adds its own colour, scaled by its
//! alpha and intensity, through a parallel `Frame::light_colors` word; palette lights keep their exact instances; the
//! colour words follow their lights when shadowed lights are moved after the plain ones; and a palette-only frame
//! after a custom one draws as a fresh renderer draws it. The colours used are far from every palette entry, so the
//! nearest-palette fallback of the parent cannot pass.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::{Color, DrawItem, DrawList, OccluderShape, Rgba, View};
use render::capture::Capturer;
use render::draw_list::camera_for_view;
use render::frame::{Frame, build_frame};
use render::readback::RgbaImage;

/// 320x180 with a half height of 9 units: 10 px per unit, the origin at pixel (160, 90).
const SIZE: [u32; 2] = [320, 180];
const BLACK: [f64; 4] = [0.0, 0.0, 0.0, 1.0];
const GREEN: Rgba = Rgba::rgb(0x3a, 0x7f, 0x20);
const VIOLET: Rgba = Rgba::rgb(0x7a, 0x3f, 0xd0);

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn light(x: i32, y: i32, radius: i32, color: Color, intensity: u8) -> DrawItem {
    DrawItem::Light {
        center: pos(x, y),
        radius: Fx::from_int(radius),
        color,
        intensity,
    }
}

fn shadowed(x: i32, y: i32, radius: i32, color: Color) -> DrawItem {
    DrawItem::LightEx {
        center: pos(x, y),
        radius: Fx::from_int(radius),
        color,
        intensity: 255,
        shadows: true,
    }
}

fn view() -> View {
    View {
        center: pos(0, 0),
        half_height: Fx::from_int(9),
    }
}

/// A white floor over the whole view, so a pixel shows the light it gets.
fn floor() -> DrawList {
    let mut list = DrawList::default();
    let rect = DrawItem::Rect {
        center: pos(0, 0),
        half: Vec2Fx::new(Fx::from_int(20), Fx::from_int(10)),
        color: Color::White,
    };
    list.push(1, false, rect);
    list
}

fn capture_on(capturer: &mut Capturer, list: &DrawList) -> RgbaImage {
    capturer
        .capture_with_ambient(list, &view(), SIZE, BLACK, 0)
        .unwrap()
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

/// How much of a light reaches the centre of pixel `(x, y)` from a light at world `(cx, cy)` of `radius` units.
fn falloff(x: u32, y: u32, cx: f64, cy: f64, radius: f64) -> f64 {
    let wx = (f64::from(x) + 0.5 - 160.0) / 10.0;
    let wy = (90.0 - f64::from(y) - 0.5) / 10.0;
    let d2 = ((wx - cx).powi(2) + (wy - cy).powi(2)) / (radius * radius);
    if d2 >= 1.0 { 0.0 } else { (1.0 - d2).powi(2) }
}

/// The sRGB a white floor shows lit only by a light of `c` at `intensity` with falloff `f`.
fn lit(c: Rgba, intensity: u8, f: f64) -> [u8; 3] {
    let k = f64::from(c.a) / 255.0 * f64::from(intensity) / 255.0 * f;
    [c.r, c.g, c.b].map(|b| to_srgb(lin(b) * k))
}

fn near(p: [u8; 4], want: [u8; 3], tolerance: u8) -> bool {
    (0..3).all(|i| p[i].abs_diff(want[i]) <= tolerance)
}

#[test]
fn a_custom_light_adds_its_colour_times_alpha_intensity_and_falloff() {
    let mut list = floor();
    list.push(
        2,
        false,
        light(0, 0, 6, Color::Rgba(GREEN.with_alpha(200)), 230),
    );
    let image = capture(&list);
    for (x, y) in [(160, 90), (175, 84), (130, 100), (200, 60), (110, 70)] {
        let want = lit(GREEN.with_alpha(200), 230, falloff(x, y, 0.0, 0.0, 6.0));
        let got = image.pixel(x, y);
        assert!(near(got, want, 3), "({x}, {y}): {got:?}, want {want:?}");
    }
}

#[test]
fn a_palette_light_and_a_custom_light_with_its_bytes_agree() {
    let [r, g, b] = Color::Orange.srgb();
    let mut palette = floor();
    palette.push(2, false, light(-2, 1, 7, Color::Orange, 200));
    let mut custom = floor();
    custom.push(
        2,
        false,
        light(-2, 1, 7, Color::Rgba(Rgba::rgb(r, g, b)), 200),
    );
    let (a, c) = (capture(&palette), capture(&custom));
    for (pa, pc) in a.pixels.chunks(4).zip(c.pixels.chunks(4)) {
        assert!(
            (0..4).all(|i| pa[i].abs_diff(pc[i]) <= 1),
            "{pa:?} vs {pc:?}"
        );
    }
}

#[test]
fn palette_lights_keep_their_instances_and_have_no_colour_words() {
    let mut list = floor();
    list.push(2, false, light(0, 0, 4, Color::Orange, 255));
    list.push(3, false, light(3, 1, 2, Color::Blue, 128));
    let frame = frame_of(&list);
    let packed: Vec<u32> = frame.lights.iter().map(|l| l.packed).collect();
    let index = |c: Color| u32::from(c.palette_index().unwrap());
    assert_eq!(
        packed,
        [
            index(Color::Orange) | 255 << 8,
            index(Color::Blue) | 128 << 8
        ]
    );
    assert!(
        frame.light_colors.iter().all(|&w| w == 0),
        "{:?}",
        frame.light_colors
    );
}

#[test]
fn custom_lights_pack_white_and_their_colour_word() {
    let mut list = floor();
    list.push(2, false, light(0, 0, 4, Color::Orange, 255));
    list.push(3, false, light(3, 1, 2, Color::Rgba(GREEN), 90));
    list.push(
        4,
        false,
        light(-3, 1, 2, Color::Rgba(VIOLET.with_alpha(0)), 90),
    );
    let frame = frame_of(&list);
    let packed: Vec<u32> = frame.lights.iter().map(|l| l.packed).collect();
    assert_eq!(
        packed,
        [
            u32::from(Color::Orange.palette_index().unwrap()) | 255 << 8,
            1 | 90 << 8
        ]
    );
    let words: Vec<u32> = (0..2)
        .map(|i| frame.light_colors.get(i).copied().unwrap_or(0))
        .collect();
    assert_eq!(words, [0, GREEN.packed()]);
}

#[test]
fn colour_words_follow_their_lights_when_shadowed_lights_are_reordered() {
    // The shadowed green light comes first in the list but is drawn after the plain violet one.
    let mut list = floor();
    list.push(2, false, shadowed(-8, 0, 5, Color::Rgba(GREEN)));
    list.push(3, false, light(8, 0, 5, Color::Rgba(VIOLET), 255));
    let wall = DrawItem::Occluder {
        origin: pos(-8, 3),
        shape: OccluderShape::rect(Vec2Fx::new(Fx::from_int(1), Fx::ratio(1, 2))),
    };
    list.push(4, false, wall);
    let image = capture(&list);
    let (green, violet) = (image.pixel(80, 90), image.pixel(240, 90));
    assert!(
        near(green, lit(GREEN, 255, falloff(80, 90, -8.0, 0.0, 5.0)), 3),
        "{green:?}"
    );
    assert!(
        near(violet, lit(VIOLET, 255, falloff(240, 90, 8.0, 0.0, 5.0)), 3),
        "{violet:?}"
    );
    // Behind the wall, the green light is shadowed.
    assert!(
        near(image.pixel(80, 30), [0, 0, 0], 3),
        "{:?}",
        image.pixel(80, 30)
    );
}

#[test]
fn a_palette_frame_after_a_custom_one_draws_as_a_fresh_renderer_draws_it() {
    let mut custom = floor();
    custom.push(2, false, light(0, 0, 6, Color::Rgba(GREEN), 255));
    custom.push(3, false, shadowed(5, 0, 4, Color::Rgba(VIOLET)));
    custom.push(4, false, light(-5, 0, 4, Color::Rgba(VIOLET), 255));
    let mut palette = floor();
    palette.push(2, false, light(0, 0, 6, Color::Orange, 255));
    palette.push(3, false, shadowed(5, 0, 4, Color::Blue));
    palette.push(4, false, light(-5, 0, 4, Color::Red, 255));
    let mut reused = Capturer::new().expect("gpu");
    capture_on(&mut reused, &custom);
    let after = capture_on(&mut reused, &palette);
    assert_eq!(after.pixels, capture(&palette).pixels);
}
