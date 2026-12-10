//! Conformance test 29 (render contract, R-4): sizes in post passes are virtual pixels, 1/720 of the output height.
//! Pixelate, scanlines and the chromatic offset drawn at 640 by 360 match the same pass at 1280 by 720 after a 2 by
//! 2 box downscale in linear light (Filtered). The scene is a lit floor filling the view, so colour changes are smooth
//! gradients and the downscale compares the passes rather than the scene's edges; for pixelate it also holds flat
//! blocks whose edges fall on whole cells at both sizes, so a block size that ignored the output would show.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::render::{CameraDesc, CameraId, PostPass, PostStage, RenderPlan};
use game::{Color, DrawItem, DrawList, View};
use render::capture::Capturer;
use render::compare::{Class, check};
use render::compose::GameFrame;
use render::post::reference::Linear;
use render::readback::RgbaImage;

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn scene(blocks: bool) -> DrawList {
    let mut list = DrawList::default();
    let floor = DrawItem::Rect {
        center: pos(0, 0),
        half: Vec2Fx::new(Fx::from_int(20), Fx::from_int(10)),
        color: Color::White,
    };
    list.push(0, false, floor);
    let lights = [
        (-6, 2, Color::Orange),
        (5, -3, Color::Cyan),
        (1, 4, Color::Pink),
    ];
    for (id, (x, y, color)) in lights.into_iter().enumerate() {
        let light = DrawItem::Light {
            center: pos(x, y),
            radius: Fx::from_int(9),
            color,
            intensity: 255,
        };
        list.push(1 + id as u32, false, light);
    }
    // Edges a whole unit apart: 20 pixels at 640 by 360 and 40 at 1280 by 720, on whole cells at both sizes.
    let flat = [
        (-7, -3, Color::Red),
        (4, 2, Color::Blue),
        (-1, 5, Color::Green),
    ];
    for (id, (x, y, color)) in flat.into_iter().filter(|_| blocks).enumerate() {
        let block = DrawItem::Rect {
            center: pos(x, y),
            half: Vec2Fx::new(Fx::from_int(2), Fx::from_int(1)),
            color,
        };
        list.push(10 + id as u32, false, block);
    }
    list
}

/// The scene, with flat blocks for pixelate, and `pass` in the World stage when given.
fn capture(capturer: &mut Capturer, pass: &PostPass, size: [u32; 2], on: bool) -> RgbaImage {
    let list = scene(matches!(pass, PostPass::Pixelate { .. }));
    let view = View {
        center: pos(0, 0),
        half_height: Fx::from_int(9),
    };
    let mut plan = RenderPlan::default();
    plan.camera(CameraId(0), CameraDesc::new(view));
    if on {
        plan.post(PostStage::World, pass.clone());
    }
    let frame = GameFrame::still(&list, &plan, view, Some(Color::Dim), 40, 30, 60);
    let (image, report) = capturer.capture_frame(&frame, size).expect("capture");
    assert!(report.warnings.is_empty() && report.fallbacks.is_empty());
    image
}

/// Each 2 by 2 block averaged in linear light (alpha linearly), encoded back to sRGB.
fn downscale(image: &RgbaImage) -> RgbaImage {
    let src = Linear::decode(image);
    let (w, h) = (src.width / 2, src.height / 2);
    let pixels = (0..h).flat_map(|y| (0..w).map(move |x| (x, y)));
    let pixels = pixels.map(|(x, y)| {
        let at = |dx: u32, dy: u32| src.fetch((2 * x + dx) as i32, (2 * y + dy) as i32);
        let block = [at(0, 0), at(1, 0), at(0, 1), at(1, 1)];
        std::array::from_fn(|c| block.iter().map(|p| p[c]).sum::<f32>() / 4.0)
    });
    let small = Linear {
        width: w,
        height: h,
        pixels: pixels.collect(),
    };
    small.encode()
}

#[test]
fn pixelate_scanlines_and_chromatic_offset_follow_the_output_height() {
    let mut capturer = Capturer::new().expect("gpu");
    let passes = [
        PostPass::Pixelate { cell: 8 },
        PostPass::Crt {
            curvature: Fx::ZERO,
            scanlines: 16,
            mask: 0,
        },
        PostPass::Chromatic {
            offset: Fx::from_int(16),
        },
    ];
    for pass in passes {
        let plain = capture(&mut capturer, &pass, [640, 360], false);
        let small = capture(&mut capturer, &pass, [640, 360], true);
        let large = capture(&mut capturer, &pass, [1280, 720], true);
        assert_ne!(small, plain, "{pass:?} changes the scene");
        check(&small, &downscale(&large), Class::Filtered)
            .unwrap_or_else(|e| panic!("{pass:?}: {e}"));
    }
}
