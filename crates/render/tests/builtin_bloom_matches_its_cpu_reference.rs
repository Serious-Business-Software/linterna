//! Conformance test 28 (render contract, R-4) for bloom: its chain of downsampling, upsampling and mixing steps,
//! run by the post chain in the World stage on both quality tiers, matches its CPU reference (Filtered) on a 64 by
//! 36 capture and at 320 by 180, and its golden capture at 320 by 180.
use fixed::{Fx, Vec2Fx, WorldPos};
use game::render::{CameraDesc, CameraId, PostPass, PostStage, Quality, RenderPlan};
use game::{Color, DrawItem, DrawList, View};
use render::capture::Capturer;
use render::compare::{Class, check};
use render::compose::GameFrame;
use render::post::reference::{Context, apply};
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

/// The pass on the GPU against its CPU reference applied to the same scene without it.
fn matches_reference(pass: &PostPass, size: [u32; 2], class: Class, quality: Quality) {
    let mut capturer = Capturer::with_shaders(&[], Some(quality)).expect("gpu");
    let input = capture(&mut capturer, None, size);
    let output = capture(&mut capturer, Some(pass), size);
    let virtual_px = (f64::from(size[1]) / 720.0) as f32;
    let cx = Context::new(virtual_px).quality(quality);
    let expected = apply(pass, &input, &cx).expect("a built-in");
    check(&output, &expected, class)
        .unwrap_or_else(|e| panic!("{pass:?} at {size:?} on {quality:?}: {e}"));
    assert_ne!(output, input, "{pass:?} at {size:?} changes the scene");
}

/// The pass at 320 by 180 against its golden capture.
fn matches_golden(pass: &PostPass, name: &str, class: Class) {
    let mut capturer = Capturer::new().expect("gpu");
    let image = capture(&mut capturer, Some(pass), GOLDEN);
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

/// The first is the golden capture's.
fn passes() -> Vec<PostPass> {
    vec![
        PostPass::Bloom {
            threshold: 120,
            intensity: Fx::from_int(2),
            radius: 160,
        },
        PostPass::Bloom {
            threshold: 200,
            intensity: Fx::ONE,
            radius: 255,
        },
        PostPass::Bloom {
            threshold: 60,
            intensity: Fx::ratio(1, 2),
            radius: 0,
        },
    ]
}

#[test]
fn bloom_matches_its_cpu_reference() {
    for quality in [Quality::Full, Quality::Reduced] {
        for pass in passes() {
            matches_reference(&pass, SMALL, Class::Filtered, quality);
            matches_reference(&pass, GOLDEN, Class::Filtered, quality);
        }
    }
}

#[test]
fn bloom_matches_its_golden_capture() {
    matches_golden(&passes()[0], "bloom", Class::Filtered);
}
