//! QW-5a: the scene transition cover. Run by the post chain in the Final stage, every shape matches its CPU reference
//! (Near); at full coverage it covers the whole output, letterbox bars and corners included, at wide and tall sizes;
//! at zero coverage it leaves the frame unchanged; a half open iris keeps its centre and covers the corners; over the
//! pass limit the cover is kept in place of the last earlier pass; and the plan describes it.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::render::{
    CameraDesc, CameraId, PostPass, PostStage, Quality, RenderPlan, TransitionShape, WipeFrom,
};
use game::{Color, DrawItem, DrawList, Rgba, View};
use render::capture::Capturer;
use render::compare::{Class, check};
use render::compose::GameFrame;
use render::plan::pass_text;
use render::plan::{BackendKind, DeviceCaps, Pass, PlanWarning, resolve};
use render::post::reference::{Context, apply};
use render::readback::RgbaImage;

const MAGENTA: Rgba = Rgba::new(255, 0, 255, 255);

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn view() -> View {
    View {
        center: pos(0, 0),
        half_height: Fx::from_int(9),
    }
}

fn scene() -> DrawList {
    let mut list = DrawList::default();
    let rects = [
        (0, 0, 13, 7, Color::White),
        (-8, -3, 3, 2, Color::Red),
        (7, 3, 4, 2, Color::Blue),
    ];
    for (id, (x, y, hx, hy, color)) in rects.into_iter().enumerate() {
        let half = Vec2Fx::new(Fx::from_int(hx), Fx::from_int(hy));
        list.push(
            id as u32,
            false,
            DrawItem::Rect {
                center: pos(x, y),
                half,
                color,
            },
        );
    }
    list
}

fn cover(shape: TransitionShape, coverage: Fx) -> PostPass {
    PostPass::Transition {
        shape,
        coverage,
        center: [640, 360],
        color: MAGENTA,
    }
}

fn shapes() -> Vec<TransitionShape> {
    vec![
        TransitionShape::Fade,
        TransitionShape::Wipe(WipeFrom::Left),
        TransitionShape::Wipe(WipeFrom::Right),
        TransitionShape::Wipe(WipeFrom::Top),
        TransitionShape::Wipe(WipeFrom::Bottom),
        TransitionShape::Iris,
    ]
}

/// The scene at `size`, with `pass` last in the Final stage when given.
fn capture(capturer: &mut Capturer, pass: Option<&PostPass>, size: [u32; 2]) -> RgbaImage {
    let list = scene();
    let mut plan = RenderPlan::default();
    plan.camera(CameraId(0), CameraDesc::new(view()));
    if let Some(pass) = pass {
        plan.post(PostStage::Final, pass.clone());
    }
    let frame = GameFrame::still(&list, &plan, view(), Some(Color::Dim), 255, 30, 60);
    let (image, report) = capturer.capture_frame(&frame, size).expect("capture");
    assert!(report.warnings.is_empty() && report.fallbacks.is_empty());
    image
}

fn pixel(image: &RgbaImage, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * image.width + x) * 4) as usize;
    image.pixels[i..i + 4].try_into().unwrap()
}

#[test]
fn every_shape_matches_its_cpu_reference() {
    let mut capturer = Capturer::new().expect("gpu");
    for size in [[64, 36], [96, 36], [36, 64]] {
        let input = capture(&mut capturer, None, size);
        for shape in shapes() {
            for coverage in [Fx::ratio(37, 100), Fx::ratio(71, 100)] {
                let pass = cover(shape, coverage);
                let output = capture(&mut capturer, Some(&pass), size);
                let virtual_px = (f64::from(size[1]) / 720.0) as f32;
                let expected = apply(&pass, &input, &Context::new(virtual_px)).expect("a built-in");
                check(&output, &expected, Class::Near)
                    .unwrap_or_else(|e| panic!("{pass:?} at {size:?}: {e}"));
                assert_ne!(output, input, "{pass:?} at {size:?} changes the frame");
            }
        }
    }
}

#[test]
fn full_coverage_covers_the_bars_and_corners_at_wide_and_tall_sizes() {
    let mut capturer = Capturer::new().expect("gpu");
    for size in [[160, 72], [72, 160]] {
        for shape in shapes() {
            let image = capture(&mut capturer, Some(&cover(shape, Fx::ONE)), size);
            let (w, h) = (size[0], size[1]);
            let spots = [
                (0, 0),
                (w - 1, 0),
                (0, h - 1),
                (w - 1, h - 1),
                (w / 2, h / 2),
                (1, h / 2),
                (w / 2, 1),
            ];
            for (x, y) in spots {
                assert_eq!(
                    pixel(&image, x, y),
                    [255, 0, 255, 255],
                    "{shape:?} at {size:?} pixel {x},{y}"
                );
            }
        }
    }
}

#[test]
fn zero_coverage_leaves_the_frame_unchanged() {
    let mut capturer = Capturer::new().expect("gpu");
    for size in [[160, 72], [64, 36]] {
        let input = capture(&mut capturer, None, size);
        for shape in shapes() {
            let output = capture(&mut capturer, Some(&cover(shape, Fx::ZERO)), size);
            check(&output, &input, Class::Near)
                .unwrap_or_else(|e| panic!("{shape:?} at {size:?}: {e}"));
        }
    }
}

#[test]
fn a_half_open_iris_keeps_its_centre_and_covers_the_corners() {
    let mut capturer = Capturer::new().expect("gpu");
    let size = [160, 90];
    let input = capture(&mut capturer, None, size);
    let image = capture(
        &mut capturer,
        Some(&cover(TransitionShape::Iris, Fx::ratio(1, 2))),
        size,
    );
    assert_eq!(pixel(&image, 80, 45), pixel(&input, 80, 45));
    for (x, y) in [(0, 0), (159, 0), (0, 89), (159, 89)] {
        assert_eq!(pixel(&image, x, y), [255, 0, 255, 255], "corner {x},{y}");
    }
}

#[test]
fn over_the_limit_the_cover_takes_the_place_of_the_last_earlier_pass() {
    let mut plan = RenderPlan::default();
    plan.camera(CameraId(0), CameraDesc::new(view()));
    for cell in 0..8 {
        plan.post(PostStage::Final, PostPass::Pixelate { cell });
    }
    let last = cover(TransitionShape::Fade, Fx::ratio(1, 2));
    plan.post(PostStage::Final, last.clone());
    let caps = DeviceCaps {
        max_texture_side: 16384,
        float_render: true,
        backend: BackendKind::Metal,
    };
    let (resolved, warnings) = resolve(&plan, [1280, 720], &caps, Quality::Full);
    let dropped = PlanWarning::PassDropped {
        stage: "final".to_string(),
        index: 7,
    };
    assert_eq!(warnings, vec![dropped]);
    let kept: Vec<(usize, PostPass)> = resolved
        .passes()
        .iter()
        .filter_map(|p| match p {
            Pass::Post { index, pass, .. } => Some((*index, pass.clone())),
            _ => None,
        })
        .collect();
    let mut expected: Vec<(usize, PostPass)> = (0..7)
        .map(|c| (c as usize, PostPass::Pixelate { cell: c }))
        .collect();
    expected.push((8, last));
    assert_eq!(kept, expected);
}

#[test]
fn the_plan_describes_the_cover() {
    let pass = PostPass::Transition {
        shape: TransitionShape::Wipe(WipeFrom::Left),
        coverage: Fx::ratio(1, 2),
        center: [100, -20],
        color: Rgba::new(10, 20, 30, 255),
    };
    assert_eq!(
        pass_text(&pass),
        "transition Wipe(Left) coverage 0.50 center 100 -20 color rgba(10, 20, 30, 255)"
    );
}
