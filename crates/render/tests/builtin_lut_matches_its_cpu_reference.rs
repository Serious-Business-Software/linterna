//! Conformance test 28 (render contract, R-4) for the LUT: run by the post chain in the World stage with its sprite
//! frame bound to texture slot 0, it matches its CPU reference (Near) on a 64 by 36 capture and at 320 by 180, and
//! its golden capture at 320 by 180. The cube is an inverting 256 by 16 strip, placed away from the page's corner so
//! only the frame's own rectangle is bound.
use fixed::{Fx, Vec2Fx, WorldPos};
use game::render::{CameraDesc, CameraId, PostPass, PostStage, RenderPlan};
use game::{Atlas, AtlasRect, AtlasSprite, SpriteId};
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
fn matches_reference(pass: &PostPass, size: [u32; 2], class: Class) {
    let mut capturer = Capturer::new().expect("gpu");
    let input = capture(&mut capturer, None, size);
    let output = capture(&mut capturer, Some(pass), size);
    let virtual_px = (f64::from(size[1]) / 720.0) as f32;
    let strip = strip();
    let cx = Context::new(virtual_px).extra(0, &strip);
    let expected = apply(pass, &input, &cx).expect("a built-in");
    check(&output, &expected, class).unwrap_or_else(|e| panic!("{pass:?} at {size:?}: {e}"));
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

/// An inverting cube: column `16 * b + r` and row `g` hold the colour `255 - 17 * (r, g, b)`.
fn strip() -> RgbaImage {
    let texels = (0..16u32).flat_map(|g| (0..256u32).map(move |x| (x, g)));
    let pixels = texels.flat_map(|(x, g)| {
        let (b, r) = (x / 16, x % 16);
        [255 - 17 * r, 255 - 17 * g, 255 - 17 * b, 255].map(|v| v as u8)
    });
    RgbaImage {
        width: 256,
        height: 16,
        pixels: pixels.collect(),
    }
}

/// An atlas of one page, 272 by 24, holding the strip at 8, 4 among red texels, as its only sprite.
fn lut() -> SpriteId {
    let strip = strip();
    let mut page = RgbaImage {
        width: 272,
        height: 24,
        pixels: [255, 0, 0, 255].repeat(272 * 24),
    };
    for y in 0..16 {
        let from = (y * 256 * 4) as usize..((y + 1) * 256 * 4) as usize;
        let at = (((y + 4) * 272 + 8) * 4) as usize;
        page.pixels[at..at + 1024].copy_from_slice(&strip.pixels[from]);
    }
    let bytes: &'static [u8] = Box::leak(page.png_bytes().unwrap().into_boxed_slice());
    let atlas: &'static Atlas = Box::leak(Box::new(Atlas {
        pages: Box::leak(vec![bytes].into_boxed_slice()),
        rects: Box::leak(vec![AtlasRect::new(0, 8, 4, 256, 16)].into_boxed_slice()),
        sprites: Box::leak(vec![AtlasSprite::new("lut", 0, 1)].into_boxed_slice()),
    }));
    atlas.sprite("lut").unwrap()
}

/// The first is the golden capture's.
fn passes() -> Vec<PostPass> {
    let lut = lut();
    vec![
        PostPass::Lut {
            lut,
            frame: 0,
            strength: 255,
        },
        PostPass::Lut {
            lut,
            frame: 1,
            strength: 128,
        },
    ]
}

#[test]
fn lut_matches_its_cpu_reference() {
    for pass in passes() {
        matches_reference(&pass, SMALL, Class::Near);
        matches_reference(&pass, GOLDEN, Class::Near);
    }
}

#[test]
fn lut_matches_its_golden_capture() {
    matches_golden(&passes()[0], "lut", Class::Near);
}
