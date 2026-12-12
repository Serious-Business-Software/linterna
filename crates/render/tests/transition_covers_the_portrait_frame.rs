//! E5 rule 6: the transition on a portrait screen. `Builtin::on_screen` sets rows 2 and 3 and re-clamps the iris
//! centre; every shape drawn by the post chain on a placed `PORTRAIT` frame matches the CPU reference given the same
//! frame (Near); full coverage covers the bars and the frame; `frame_uniforms_px` carries the given pixel size; and
//! zero rows reproduce the landscape output.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::render::{
    CameraDesc, CameraId, PostPass, PostStage, RenderPlan, TransitionShape, WipeFrom,
};
use game::{Color, DrawItem, DrawList, Rgba, Screen, ScreenSetup, View};
use render::capture::Capturer;
use render::compare::{Class, check};
use render::compose::GameFrame;
use render::plan::uniforms::{frame_uniforms, frame_uniforms_px};
use render::post::builtin;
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
        (-3, -5, 3, 2, Color::Red),
        (3, 5, 4, 2, Color::Blue),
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

fn cover(shape: TransitionShape, coverage: Fx, center: [i16; 2]) -> PostPass {
    PostPass::Transition {
        shape,
        coverage,
        center,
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

/// Phone placements and a desktop one: a tall phone with insets (bottom aligned), and a wide window (pillarboxed).
fn setups() -> Vec<(ScreenSetup, [u32; 2])> {
    let phone = ScreenSetup {
        screen: Screen::PORTRAIT,
        insets: [0, 6, 0, 3],
        phone: true,
    };
    let desk = ScreenSetup {
        screen: Screen::PORTRAIT,
        insets: [0; 4],
        phone: false,
    };
    vec![(phone, [36, 80]), (desk, [64, 48]), (desk, [36, 64])]
}

#[test]
fn on_screen_sets_the_rows_and_clamps_the_centre() {
    let pass = cover(TransitionShape::Iris, Fx::ratio(1, 2), [2560, -720]);
    let landscape = builtin(&pass).expect("a built-in");
    assert_eq!(landscape.params[2], [Fx::ZERO; 4]);
    assert_eq!(landscape.params[3], [Fx::ZERO; 4]);
    let placed = landscape.clone().on_screen([0, 6, 36, 64], [720, 1280]);
    assert_eq!(placed.params[2], [0, 6, 36, 64].map(Fx::from_int));
    assert_eq!(
        placed.params[3],
        [Fx::from_int(720), Fx::from_int(1280), Fx::ZERO, Fx::ZERO]
    );
    assert_eq!(
        placed.params[0][2],
        Fx::from_int(1440),
        "x clamped to 2 * 720"
    );
    assert_eq!(placed.params[0][3], Fx::from_int(-720), "y within -1280");
    assert_eq!(placed.params[1], landscape.params[1]);
    let fade = builtin(&PostPass::Vignette {
        strength: 100,
        radius: Fx::ONE,
        color: MAGENTA,
    })
    .expect("a built-in");
    assert_eq!(
        fade.clone().on_screen([0, 6, 36, 64], [720, 1280]),
        fade,
        "other built-ins are unchanged"
    );
}

#[test]
fn every_shape_matches_its_cpu_reference_on_a_portrait_frame() {
    for (setup, size) in setups() {
        let mut capturer = Capturer::new().expect("gpu");
        capturer.set_screen(setup);
        let input = capture(&mut capturer, None, size);
        let frame = setup.place(size).rect;
        let virtual_px = (f64::from(frame[3]) / 1280.0) as f32;
        let cx = Context::new(virtual_px).screen(frame, setup.screen.size);
        for shape in shapes() {
            for coverage in [Fx::ratio(37, 100), Fx::ratio(71, 100)] {
                let pass = cover(shape, coverage, [360, 640]);
                let output = capture(&mut capturer, Some(&pass), size);
                let expected = apply(&pass, &input, &cx).expect("a built-in");
                check(&output, &expected, Class::Near)
                    .unwrap_or_else(|e| panic!("{pass:?} at {size:?}: {e}"));
                assert_ne!(output, input, "{pass:?} at {size:?} changes the frame");
            }
        }
    }
}

#[test]
fn full_coverage_covers_the_bars_and_the_frame() {
    for (setup, size) in setups() {
        let mut capturer = Capturer::new().expect("gpu");
        capturer.set_screen(setup);
        for shape in shapes() {
            let image = capture(
                &mut capturer,
                Some(&cover(shape, Fx::ONE, [360, 640])),
                size,
            );
            let (w, h) = (size[0], size[1]);
            for (x, y) in [
                (0, 0),
                (w - 1, 0),
                (0, h - 1),
                (w - 1, h - 1),
                (w / 2, h / 2),
                (1, h / 2),
                (w / 2, 1),
            ] {
                assert_eq!(
                    image.pixel(x, y),
                    [255, 0, 255, 255],
                    "{shape:?} at {size:?} pixel {x},{y}"
                );
            }
        }
    }
}

#[test]
fn frame_uniforms_px_carries_the_pixel_size() {
    let px = frame_uniforms_px(30, 60, 0.5, [36, 80], 0.05);
    assert_eq!(px.virtual_px, 0.05);
    let old = frame_uniforms(30, 60, 0.5, [64, 36], 36);
    assert_eq!(
        old,
        frame_uniforms_px(30, 60, 0.5, [64, 36], (36.0f64 / 720.0) as f32)
    );
}

#[test]
fn a_landscape_setup_reproduces_todays_transition() {
    for size in [[64, 36], [36, 64]] {
        for shape in shapes() {
            let pass = cover(shape, Fx::ratio(37, 100), [640, 360]);
            let plain = capture(&mut Capturer::new().expect("gpu"), Some(&pass), size);
            let mut set = Capturer::new().expect("gpu");
            set.set_screen(ScreenSetup::default());
            assert_eq!(
                plain.pixels,
                capture(&mut set, Some(&pass), size).pixels,
                "{shape:?} at {size:?}"
            );
        }
    }
}
