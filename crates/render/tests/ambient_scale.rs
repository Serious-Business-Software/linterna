//! CL-2: the ambient level was applied as a linear light multiplier, so ambient 64 showed a white floor at sRGB 137,
//! more than half as bright as daylight. `RenderPlan::ambient_scale(AmbientScale::Perceptual)` reads the level as
//! sRGB, so a white floor shows at the level itself (64 shows as 64), on the legacy path and the composed one (camera
//! and target overrides), with lights adding over it as before. The default stays `Linear`, byte for byte.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::render::{AmbientScale, CameraDesc, CameraId, RenderPlan};
use game::{Color, DrawItem, DrawList, Space, View};
use render::capture::{Capturer, describe_plan};
use render::compose::GameFrame;
use render::readback::RgbaImage;

/// 320x180 with a half height of 9 units: 10 px per unit, the origin at pixel (160, 90).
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

fn rect(x: i32, y: i32, hx: i32, hy: i32, color: Color) -> DrawItem {
    DrawItem::Rect {
        center: pos(x, y),
        half: Vec2Fx::new(Fx::from_int(hx), Fx::from_int(hy)),
        color,
    }
}

/// A white floor over the whole view and a white HUD square at pixel (300, 15).
fn floor() -> DrawList {
    let mut list = DrawList::default();
    list.push(1, false, rect(0, 0, 20, 10, Color::White));
    list.push_in(
        Space::Screen,
        9,
        false,
        rect(1200, 60, 40, 40, Color::White),
    );
    list
}

fn perceptual() -> RenderPlan {
    let mut plan = RenderPlan::default();
    plan.ambient_scale(AmbientScale::Perceptual);
    plan
}

fn capture(list: &DrawList, plan: &RenderPlan, ambient: u8) -> (RgbaImage, bool) {
    let frame = GameFrame::still(list, plan, view(), Some(Color::Black), ambient, 0, 60);
    let (image, report) = Capturer::new()
        .expect("gpu")
        .capture_frame(&frame, SIZE)
        .unwrap();
    (image, report.legacy_path)
}

fn srgb_to_linear(s: f64) -> f64 {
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
    (s.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn near(p: [u8; 4], want: u8) -> bool {
    (0..3).all(|i| p[i].abs_diff(want) <= 3)
}

#[test]
fn the_default_scale_is_linear_and_unchanged() {
    assert_eq!(
        RenderPlan::default().ambient_scale_mode(),
        AmbientScale::Linear
    );
    let (image, legacy) = capture(&floor(), &RenderPlan::default(), 64);
    assert!(legacy);
    let want = to_srgb(64.0 / 255.0);
    let p = image.pixel(40, 40);
    assert!(near(p, want), "{p:?}, want {want}");
}

#[test]
fn perceptual_ambient_shows_a_white_floor_at_its_level() {
    for level in [16u8, 40, 64, 128, 200] {
        let (image, legacy) = capture(&floor(), &perceptual(), level);
        assert!(legacy, "the ambient scale alone keeps the legacy path");
        let p = image.pixel(40, 40);
        assert!(near(p, level), "level {level}: {p:?}");
        assert_eq!(
            &image.pixel(300, 15)[..3],
            &[255, 255, 255],
            "the HUD is never darkened"
        );
    }
}

#[test]
fn perceptual_ends_match_linear_ends() {
    for level in [0u8, 255] {
        let (a, _) = capture(&floor(), &perceptual(), level);
        let (b, _) = capture(&floor(), &RenderPlan::default(), level);
        assert_eq!(a.pixels, b.pixels, "level {level}");
    }
}

#[test]
fn lights_add_over_the_perceptual_ambient() {
    let mut list = floor();
    list.push(
        2,
        false,
        DrawItem::Light {
            center: pos(0, 0),
            radius: Fx::from_int(4),
            color: Color::White,
            intensity: 128,
        },
    );
    let (image, _) = capture(&list, &perceptual(), 40);
    // Pixel (170, 89) is 1.05 units right and 0.05 up of the light.
    let d2 = (1.05f64 * 1.05 + 0.05 * 0.05) / 16.0;
    let lit = srgb_to_linear(40.0 / 255.0) + (128.0 / 255.0) * (1.0 - d2).powi(2);
    let want = to_srgb(lit);
    let p = image.pixel(170, 89);
    assert!(near(p, want), "{p:?}, want {want}");
    assert!(
        near(image.pixel(10, 10), 40),
        "past the radius only the ambient is left"
    );
}

#[test]
fn camera_overrides_follow_the_scale() {
    let mut plan = perceptual();
    plan.camera(CameraId(0), CameraDesc::new(view()).ambient(64));
    let (image, legacy) = capture(&floor(), &plan, 255);
    assert!(!legacy);
    let p = image.pixel(40, 40);
    assert!(near(p, 64), "{p:?}");
    let mut linear = RenderPlan::default();
    linear.camera(CameraId(0), CameraDesc::new(view()).ambient(64));
    let (image, _) = capture(&floor(), &linear, 255);
    let want = to_srgb(64.0 / 255.0);
    assert!(near(image.pixel(40, 40), want), "the default stays linear");
}

#[test]
fn the_plan_description_names_the_scale() {
    let report = Default::default();
    assert!(
        describe_plan(&perceptual(), &report).contains("ambient perceptual"),
        "{}",
        describe_plan(&perceptual(), &report)
    );
    assert_eq!(
        describe_plan(&RenderPlan::default(), &report),
        "plan: default"
    );
}
