//! Q-4, conformance test 28 of the render contract for the colour vision filters: each filter (and a half strength
//! one) run by the post chain in the World stage matches its CPU reference (Near) on a 64 by 36 capture and at 320 by
//! 180, a filter after a grade matches the reference chain that keeps linear floats between them and rounds once, and
//! each filter at full strength matches its CPU reference and its golden capture on a flat scene at 320 by 180.
//!
//! The goldens use a flat scene on purpose. Captured on one GPU and checked on another, the lit scene's gradients and
//! edges already differ by a few levels before any pass runs, and a simulation matrix amplifies that: its rows mix
//! channels with large coefficients of both signs, so a channel can land near black, where the sRGB encoding is
//! steepest (12.92 times). Moving every other pixel of the lit input up by 1 sRGB level moves simulated protanopia's
//! output by up to 5 levels, and by 3 levels up to 12, which is what lavapipe against a Metal golden showed (13). The
//! flat scene has only palette colours with edges on whole pixels at full ambient light, so every conforming GPU
//! draws it byte for byte the same, which the golden test checks first; the matrix itself is then held to Near.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::render::{CameraDesc, CameraId, ColorFilter, PostPass, PostStage, RenderPlan};
use game::{Color, DrawItem, DrawList, Rgba, View};
use render::capture::Capturer;
use render::compare::{Class, check};
use render::compose::GameFrame;
use render::post::reference::{Context, apply, apply_chain};
use render::readback::RgbaImage;

const SMALL: [u32; 2] = [64, 36];
const GOLDEN: [u32; 2] = [320, 180];

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn rect(x: i32, y: i32, hx: i32, hy: i32, color: Color) -> DrawItem {
    DrawItem::Rect {
        center: pos(x, y),
        half: Vec2Fx::new(Fx::from_int(hx), Fx::from_int(hy)),
        color,
    }
}

fn light(x: i32, y: i32, radius: i32, color: Color) -> DrawItem {
    DrawItem::Light {
        center: pos(x, y),
        radius: Fx::from_int(radius),
        color,
        intensity: 255,
    }
}

/// Flat shapes with edges on whole pixels, lit by two coloured lights for smooth gradients.
fn scene() -> DrawList {
    let mut list = DrawList::default();
    let items = [
        rect(0, 0, 13, 7, Color::White),
        rect(-8, -3, 3, 2, Color::Red),
        rect(7, 3, 4, 2, Color::Blue),
        rect(2, -4, 2, 3, Color::Green),
        rect(-3, 4, 3, 1, Color::Yellow),
        light(-5, 1, 8, Color::Orange),
        light(6, -2, 7, Color::Cyan),
    ];
    for (id, item) in items.into_iter().enumerate() {
        list.push(id as u32, false, item);
    }
    list
}

/// The scene through one camera on the game's view, with `pass` in the World stage when given.
fn capture(capturer: &mut Capturer, pass: Option<&PostPass>, size: [u32; 2]) -> RgbaImage {
    let list = scene();
    let view = View {
        center: pos(0, 0),
        half_height: Fx::from_int(9),
    };
    let mut plan = RenderPlan::default();
    plan.camera(CameraId(0), CameraDesc::new(view));
    if let Some(pass) = pass {
        plan.post(PostStage::World, pass.clone());
    }
    let frame = GameFrame::still(&list, &plan, view, Some(Color::Dim), 120, 30, 60);
    let (image, report) = capturer.capture_frame(&frame, size).expect("capture");
    assert!(report.warnings.is_empty() && report.fallbacks.is_empty());
    image
}

/// Twelve flat rectangles, one per palette colour, with edges on whole pixels at 320 by 180 and no lights.
fn flat_scene() -> DrawList {
    let colors = [
        Color::White,
        Color::Gray,
        Color::Red,
        Color::Orange,
        Color::Yellow,
        Color::Green,
        Color::Cyan,
        Color::Blue,
        Color::Purple,
        Color::Pink,
        Color::Black,
        Color::Dim,
    ];
    let mut list = DrawList::default();
    for (i, color) in colors.into_iter().enumerate() {
        let (col, row) = (i as i32 % 6, i as i32 / 6);
        list.push(
            i as u32,
            false,
            rect(col * 5 - 12, row * 8 - 4, 2, 3, color),
        );
    }
    list
}

/// The flat scene at 320 by 180 at full ambient light, with `pass` in the World stage when given.
fn capture_flat(capturer: &mut Capturer, pass: Option<&PostPass>) -> RgbaImage {
    let list = flat_scene();
    let view = View {
        center: pos(0, 0),
        half_height: Fx::from_int(9),
    };
    let mut plan = RenderPlan::default();
    plan.camera(CameraId(0), CameraDesc::new(view));
    if let Some(pass) = pass {
        plan.post(PostStage::World, pass.clone());
    }
    let frame = GameFrame::still(&list, &plan, view, Some(Color::Dim), 255, 30, 60);
    let (image, report) = capturer.capture_frame(&frame, GOLDEN).expect("capture");
    assert!(report.warnings.is_empty() && report.fallbacks.is_empty());
    image
}

/// The pass on the GPU against its CPU reference applied to the same scene without it.
fn matches_reference(pass: &PostPass, size: [u32; 2], class: Class) {
    let mut capturer = Capturer::new().expect("gpu");
    let input = capture(&mut capturer, None, size);
    let output = capture(&mut capturer, Some(pass), size);
    let virtual_px = (f64::from(size[1]) / 720.0) as f32;
    let expected = apply(pass, &input, &Context::new(virtual_px)).expect("a built-in");
    check(&output, &expected, class).unwrap_or_else(|e| panic!("{pass:?} at {size:?}: {e}"));
    assert_ne!(output, input, "{pass:?} at {size:?} changes the scene");
}

/// The pass at 320 by 180 against its golden capture.
fn matches_golden(pass: &PostPass, name: &str, class: Class) {
    let mut capturer = Capturer::new().expect("gpu");
    let image = capture_flat(&mut capturer, Some(pass));
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let actual = root.join(format!("../../target/post-{name}-actual.png"));
    image.write_png(&actual).unwrap();
    let golden = std::fs::read(root.join(format!("tests/data/post-{name}.png"))).unwrap();
    let mut reader = png::Decoder::new(golden.as_slice()).read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut pixels).unwrap();
    pixels.truncate(info.buffer_size());
    let golden = RgbaImage {
        width: info.width,
        height: info.height,
        pixels,
    };
    check(&image, &golden, class).unwrap_or_else(|e| panic!("{e}; see {}", actual.display()));
}

fn filter(filter: ColorFilter, strength: u8) -> PostPass {
    PostPass::ColorFilter { filter, strength }
}

/// The golden name of each filter but `Off`.
fn named() -> Vec<(ColorFilter, &'static str)> {
    vec![
        (ColorFilter::Protanopia, "protanopia"),
        (ColorFilter::Deuteranopia, "deuteranopia"),
        (ColorFilter::Tritanopia, "tritanopia"),
        (ColorFilter::SimulateProtanopia, "simulate-protanopia"),
        (ColorFilter::SimulateDeuteranopia, "simulate-deuteranopia"),
        (ColorFilter::SimulateTritanopia, "simulate-tritanopia"),
        (ColorFilter::HighContrast, "high-contrast"),
    ]
}

#[test]
fn every_filter_matches_its_cpu_reference() {
    for (f, _) in named() {
        for strength in [255, 128] {
            matches_reference(&filter(f, strength), SMALL, Class::Near);
            matches_reference(&filter(f, strength), GOLDEN, Class::Near);
        }
    }
}

#[test]
fn a_filter_after_a_grade_rounds_once_like_its_reference_chain() {
    let grade = PostPass::Grade {
        exposure: Fx::ratio(1, 2),
        contrast: Fx::ratio(3, 2),
        saturation: Fx::ratio(1, 2),
        tint: Rgba::new(255, 200, 180, 255),
    };
    let passes = [grade, filter(ColorFilter::Deuteranopia, 255)];
    let mut capturer = Capturer::new().expect("gpu");
    let input = capture(&mut capturer, None, GOLDEN);
    let list = scene();
    let view = View {
        center: pos(0, 0),
        half_height: Fx::from_int(9),
    };
    let mut plan = RenderPlan::default();
    plan.camera(CameraId(0), CameraDesc::new(view));
    for pass in &passes {
        plan.post(PostStage::World, pass.clone());
    }
    let frame = GameFrame::still(&list, &plan, view, Some(Color::Dim), 120, 30, 60);
    let (output, _) = capturer.capture_frame(&frame, GOLDEN).expect("capture");
    let expected = apply_chain(&passes, &input, &Context::new(0.25)).expect("built-ins");
    check(&output, &expected, Class::Near).unwrap();
}

#[test]
fn off_and_zero_strength_leave_the_scene_unchanged() {
    let mut capturer = Capturer::new().expect("gpu");
    let input = capture(&mut capturer, None, SMALL);
    for pass in [
        filter(ColorFilter::Off, 255),
        filter(ColorFilter::Protanopia, 0),
    ] {
        let output = capture(&mut capturer, Some(&pass), SMALL);
        check(&output, &input, Class::Near).unwrap_or_else(|e| panic!("{pass:?}: {e}"));
    }
}

#[test]
fn the_flat_scene_is_palette_colours_only_and_every_filter_matches_its_reference_on_it() {
    let mut capturer = Capturer::new().expect("gpu");
    let input = capture_flat(&mut capturer, None);
    for p in input.pixels.chunks_exact(4) {
        let rgb = [p[0], p[1], p[2]];
        assert!(
            game::draw::PALETTE_SRGB.contains(&rgb) && p[3] == 255,
            "{p:?} is not a palette colour"
        );
    }
    for (f, _) in named() {
        let pass = filter(f, 255);
        let output = capture_flat(&mut capturer, Some(&pass));
        let expected = apply(&pass, &input, &Context::new(0.25)).expect("a built-in");
        check(&output, &expected, Class::Near).unwrap_or_else(|e| panic!("{pass:?}: {e}"));
    }
}

/// Near holds across GPUs because the flat scene is drawn the same everywhere (see the top of this file).
#[test]
fn every_filter_matches_its_golden_capture() {
    for (f, name) in named() {
        matches_golden(&filter(f, 255), &format!("color-{name}"), Class::Near);
    }
}
