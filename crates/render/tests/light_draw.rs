//! Lights on the GPU: below full daylight the world is multiplied by a light buffer (the ambient level plus each
//! light's smooth radial falloff, added up and capped at daylight), screen items stay as they are, and golden
//! captures that desktop (Metal) and the Linux gate (lavapipe) must both match within 3 per channel.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::{Color, DrawItem, DrawList, Space, View};
use render::capture::Capturer;
use render::readback::RgbaImage;

/// 320x180 with a half height of 9 units: 10 px per unit, the origin at pixel (160, 90).
const SIZE: [u32; 2] = [320, 180];
const BLACK: [f64; 4] = [0.0, 0.0, 0.0, 1.0];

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

fn rect(x: i32, y: i32, hx: i32, hy: i32, color: Color) -> DrawItem {
    DrawItem::Rect {
        center: pos(x, y),
        half: Vec2Fx::new(Fx::from_int(hx), Fx::from_int(hy)),
        color,
    }
}

/// A white floor over the whole view, so a pixel shows the light it gets.
fn floor() -> DrawList {
    let mut list = DrawList::default();
    list.push(1, false, rect(0, 0, 20, 10, Color::White));
    list
}

fn capture(list: &DrawList, ambient: u8) -> RgbaImage {
    let view = View {
        center: pos(0, 0),
        half_height: Fx::from_int(9),
    };
    Capturer::new()
        .expect("gpu")
        .capture_with_ambient(list, &view, SIZE, BLACK, ambient)
        .unwrap()
}

fn to_srgb(l: f64) -> u8 {
    let s = if l <= 0.0031308 {
        l * 12.92
    } else {
        1.055 * l.powf(1.0 / 2.4) - 0.055
    };
    (s.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// How much of a light reaches the centre of pixel `(x, y)` from a light at world `(cx, cy)` of `radius` units.
fn falloff(x: u32, y: u32, cx: f64, cy: f64, radius: f64) -> f64 {
    let wx = (f64::from(x) + 0.5 - 160.0) / 10.0;
    let wy = (90.0 - f64::from(y) - 0.5) / 10.0;
    let d2 = ((wx - cx).powi(2) + (wy - cy).powi(2)) / (radius * radius);
    if d2 >= 1.0 { 0.0 } else { (1.0 - d2).powi(2) }
}

fn near(actual: u8, expected: u8) -> bool {
    actual.abs_diff(expected) <= 3
}

#[test]
fn full_daylight_draws_the_world_as_is_whatever_the_lights() {
    let plain = floor();
    let mut lit = floor();
    lit.push(2, false, light(0, 0, 4, Color::Orange, 255));
    lit.push(3, false, light(3, 1, 2, Color::Blue, 128));
    assert_eq!(capture(&lit, 255).pixels, capture(&plain, 255).pixels);
}

#[test]
fn ambient_darkens_the_world_but_not_the_screen() {
    let mut list = floor();
    list.push_in(
        Space::Screen,
        9,
        false,
        rect(1200, 60, 40, 40, Color::White),
    );
    let image = capture(&list, 64);
    let dark = to_srgb(64.0 / 255.0);
    let p = image.pixel(40, 40);
    assert!((0..3).all(|i| near(p[i], dark)), "{p:?}, want {dark}");
    let hud = image.pixel(300, 15);
    assert_eq!(
        &hud[..3],
        &[255, 255, 255],
        "screen items are never darkened"
    );
}

#[test]
fn pitch_dark_with_no_lights_is_black() {
    let p = capture(&floor(), 0).pixel(160, 90);
    assert!(p[..3].iter().all(|&c| c <= 1), "{p:?}");
}

#[test]
fn one_light_fades_smoothly_from_its_centre_to_the_ambient_level() {
    let mut list = floor();
    list.push(2, false, light(0, 0, 4, Color::White, 255));
    let image = capture(&list, 64);
    let ambient = 64.0 / 255.0;
    let mut last = 256;
    for x in (160..220).step_by(5) {
        let expected = to_srgb((ambient + falloff(x, 89, 0.0, 0.0, 4.0)).min(1.0));
        let p = image.pixel(x, 89);
        assert!(
            (0..3).all(|i| near(p[i], expected)),
            "x {x}: {p:?}, want {expected}"
        );
        assert!(
            u32::from(p[0]) <= last,
            "brightness never rises away from the light"
        );
        last = u32::from(p[0]);
    }
    assert_eq!(image.pixel(160, 89)[0], 255, "the centre is full daylight");
    assert!(
        near(image.pixel(215, 89)[0], to_srgb(ambient)),
        "past the radius only the ambient level is left"
    );
}

#[test]
fn a_coloured_light_tints_what_it_lights() {
    let mut list = floor();
    list.push(2, false, light(0, 0, 4, Color::Orange, 255));
    let p = capture(&list, 0).pixel(160, 89);
    assert!(p[0] > 230 && p[1] > 130 && p[1] < 170 && p[2] < 70, "{p:?}");
}

#[test]
fn two_overlapping_lights_add_up_but_never_past_daylight() {
    let mut one = floor();
    one.push(2, false, light(-2, 0, 4, Color::White, 128));
    let mut two = floor();
    two.push(2, false, light(-2, 0, 4, Color::White, 128));
    two.push(3, false, light(2, 0, 4, Color::White, 128));
    let (a, b) = (capture(&one, 64), capture(&two, 64));
    let half = 128.0 / 255.0;
    let both =
        64.0 / 255.0 + half * (falloff(160, 89, -2.0, 0.0, 4.0) + falloff(160, 89, 2.0, 0.0, 4.0));
    let p = b.pixel(160, 89);
    assert!(near(p[0], to_srgb(both)), "{p:?}, want {}", to_srgb(both));
    assert!(
        p[0] > a.pixel(160, 89)[0],
        "the overlap is brighter than one light"
    );
    let mut stacked = floor();
    for id in 2..6 {
        stacked.push(id, false, light(0, 0, 4, Color::White, 255));
    }
    assert_eq!(&capture(&stacked, 64).pixel(160, 89)[..3], &[255, 255, 255]);
}

/// A scene of coloured floor tiles at night, as a light scene for the goldens.
fn tiles() -> DrawList {
    let mut list = DrawList::default();
    let colors = [
        Color::Gray,
        Color::Green,
        Color::Blue,
        Color::Red,
        Color::Yellow,
        Color::Purple,
    ];
    for (i, c) in colors.iter().enumerate() {
        let x = i as i32 * 6 - 15;
        list.push(10 + i as u32, false, rect(x, 0, 3, 8, *c));
    }
    list.push_in(Space::Screen, 30, false, rect(80, 40, 60, 20, Color::White));
    list
}

fn assert_golden(image: &RgbaImage, golden: &[u8], name: &str) {
    let actual = std::env::temp_dir().join(format!("{}-{name}-actual.png", std::process::id()));
    image.write_png(&actual).unwrap();
    let mut reader = png::Decoder::new(golden).read_info().unwrap();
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
        "{name}: pixels off by more than 3; see {}",
        actual.display()
    );
}

/// The scene with one orange torch at ambient 64.
fn one_light_scene() -> RgbaImage {
    let mut list = tiles();
    list.push(2, false, light(-4, 1, 6, Color::Orange, 255));
    capture(&list, 64)
}

/// The scene with two overlapping white lights at ambient 64.
fn two_light_scene() -> RgbaImage {
    let mut list = tiles();
    list.push(2, false, light(-3, 0, 5, Color::White, 160));
    list.push(3, false, light(3, -1, 5, Color::Cyan, 160));
    capture(&list, 64)
}

#[test]
fn the_one_light_scene_matches_the_golden_capture() {
    assert_golden(
        &one_light_scene(),
        include_bytes!("data/light-one.png"),
        "light-one",
    );
}

#[test]
fn the_two_light_scene_matches_the_golden_capture() {
    assert_golden(
        &two_light_scene(),
        include_bytes!("data/light-two.png"),
        "light-two",
    );
}
