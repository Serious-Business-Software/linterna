//! E5 rule 5's CPU half: the plan's screen pass is the placed frame, the screen camera and viewport follow the
//! setup with and without bleed, and clips map through the frame.

use fixed::{Fx, WorldPos};
use game::render::{HudResolution, Quality, RenderPlan, Resolution, Scale};
use game::{ClipRect, Screen, ScreenSetup};
use render::frame::{letterbox, screen_camera, screen_camera_in};
use render::pipeline::{clip_scissor, clip_scissor_in};
use render::plan::{BackendKind, DeviceCaps, Pass, resolve, resolve_for};

const CAPS: DeviceCaps = DeviceCaps {
    max_texture_side: 4096,
    float_render: false,
    backend: BackendKind::Gl,
};

fn phone() -> ScreenSetup {
    ScreenSetup {
        screen: Screen::PORTRAIT,
        insets: [0, 177, 0, 102],
        phone: true,
    }
}

fn screen_rect(plan: &RenderPlan, size: [u32; 2], setup: &ScreenSetup) -> [u32; 4] {
    let (resolved, _) = resolve_for(plan, size, &CAPS, Quality::Full, setup);
    let rects: Vec<_> = resolved
        .passes()
        .iter()
        .filter_map(|p| match p {
            Pass::Screen { rect } => Some(*rect),
            _ => None,
        })
        .collect();
    assert_eq!(rects.len(), 1);
    rects[0]
}

fn fixed(hud: HudResolution) -> RenderPlan {
    let mut plan = RenderPlan::default();
    plan.resolution(Resolution::Fixed {
        size: [393, 852],
        scale: Scale::Integer,
        hud,
    });
    plan
}

#[test]
fn the_screen_pass_is_the_placed_frame() {
    let plan = RenderPlan::default();
    assert_eq!(
        screen_rect(&plan, [1179, 2556], &phone()),
        [0, 358, 1179, 2096]
    );
    // A native HUD under a fixed resolution places in the output.
    let native = fixed(HudResolution::Native);
    assert_eq!(
        screen_rect(&native, [1179, 2556], &phone()),
        [0, 358, 1179, 2096]
    );
    // A scene-sized HUD places in the scene with the insets scaled up to whole pixels: 59 and 34.
    let scene = fixed(HudResolution::Fixed);
    let expected = Screen::PORTRAIT
        .place([393, 852], [0, 59, 0, 34], true)
        .rect;
    assert_eq!(screen_rect(&scene, [1179, 2556], &phone()), expected);
    assert_eq!(expected, [0, 120, 393, 698]);
}

#[test]
fn resolve_is_resolve_for_the_default_setup() {
    for size in [[1280, 720], [1280, 800], [1179, 2556], [7, 3]] {
        for plan in [
            RenderPlan::default(),
            fixed(HudResolution::Fixed),
            fixed(HudResolution::Native),
        ] {
            let a = resolve(&plan, size, &CAPS, Quality::Full);
            let b = resolve_for(&plan, size, &CAPS, Quality::Full, &ScreenSetup::default());
            assert_eq!(format!("{a:?}"), format!("{b:?}"));
        }
    }
    assert_eq!(
        screen_rect(&RenderPlan::default(), [1280, 800], &ScreenSetup::default()),
        letterbox([1280, 800])
    );
}

#[test]
fn the_camera_covers_the_frame_without_bleed() {
    let setup = ScreenSetup {
        screen: Screen::PORTRAIT.bleed(false),
        ..phone()
    };
    let (camera, viewport) = screen_camera_in(&setup, [1179, 2556]);
    assert_eq!(viewport, [0, 358, 1179, 2096]);
    assert_eq!(
        camera.center,
        WorldPos::from_units(Fx::from_int(360), Fx::from_int(640))
    );
    assert_eq!(camera.half_extent_units, [360.0, 640.0]);
    // Odd sizes centre on the exact half.
    let odd = ScreenSetup {
        screen: Screen::new(321, 7),
        ..ScreenSetup::default()
    };
    let (camera, _) = screen_camera_in(&odd, [321, 7]);
    assert_eq!(
        camera.center,
        WorldPos::from_units(Fx::ratio(321, 2), Fx::ratio(7, 2))
    );
    assert_eq!(camera.half_extent_units, [160.5, 3.5]);
    // Landscape is the old camera and letterbox.
    for size in [[1280, 720], [1179, 2556], [2556, 1179]] {
        let (camera, viewport) = screen_camera_in(&ScreenSetup::default(), size);
        assert_eq!(camera, screen_camera());
        assert_eq!(viewport, letterbox(size));
    }
}

#[test]
fn the_camera_maps_the_whole_area_with_bleed() {
    let (camera, viewport) = screen_camera_in(&phone(), [1179, 2556]);
    assert_eq!(viewport, [0, 0, 1179, 2556]);
    // Pixel p maps to (p - x) * 720 / 1179 across and (p - 358) * 1280 / 2096 down.
    let sy = 1280.0 / 2096.0;
    let cy = (1278.0 - 358.0) * sy;
    let hy = 1278.0 * sy;
    let units = |v: Fx| f64::from(v.raw()) / 65536.0;
    let d = WorldPos::default().delta_to(camera.center);
    assert!((units(d.x) - 360.0).abs() < 1e-4);
    assert!((units(d.y) - cy).abs() < 1e-4);
    assert_eq!(camera.half_extent_units, [360.0, hy as f32]);
    // The top edge of the area is above the frame by 358 pixels.
    assert!((cy - hy - (-358.0 * sy)).abs() < 1e-3);
    // An empty frame falls back to the frame camera and an empty viewport.
    let (_, viewport) = screen_camera_in(&phone(), [100, 200]);
    assert_eq!(viewport[2] * viewport[3], 0);
}

#[test]
fn clips_map_through_the_frame() {
    let clip = |x: i16, y: i16, w: u16, h: u16| ClipRect { x, y, w, h };
    // Landscape without bleed is the old scissor.
    for c in [
        clip(0, 0, 1280, 720),
        clip(-50, -20, 400, 300),
        clip(1200, 700, 200, 100),
        clip(13, 7, 1, 1),
    ] {
        for size in [[1280, 720], [1366, 768], [1280, 800]] {
            let area = letterbox(size);
            assert_eq!(
                clip_scissor_in(c, area, [1280, 720], None),
                clip_scissor(c, area)
            );
        }
    }
    let frame = [0, 358, 1179, 2096];
    // Without bleed a clip past the frame stops at its edge.
    assert_eq!(
        clip_scissor_in(clip(0, -100, 720, 200), frame, [720, 1280], None),
        [0, 358, 1179, 163]
    );
    // With bleed it reaches into the bar above, floored, and stops at the bounds.
    let bounds = Some([0, 0, 1179, 2556]);
    assert_eq!(
        clip_scissor_in(clip(0, -100, 720, 200), frame, [720, 1280], bounds),
        [0, 194, 1179, 327]
    );
    assert_eq!(
        clip_scissor_in(clip(-10, -1000, 10, 100), frame, [720, 1280], bounds),
        [0, 0, 0, 0]
    );
    // -1 virtual pixel is floored to the pixel row below the edge, not truncated towards it.
    assert_eq!(
        clip_scissor_in(clip(0, -1, 720, 1), frame, [720, 1280], bounds)[1],
        356
    );
}
