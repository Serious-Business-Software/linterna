//! Render contract conformance test 20: a 320 by 180 scene drawn into 1280 by 720 and 1366 by 768 outputs. Every
//! scene texel is an exact 4 by 4 block, centred with whole-pixel offsets, the bars take the background colour, the
//! HUD draws into the scene (`HudResolution::Fixed`) or at the output's size after the upscale (`Native`), and the
//! pointer camera maps each window pixel back to the world point the scene shows there. Without a fixed resolution,
//! the pointer and listener cameras follow the flagged camera's rectangle.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::render::{CameraDesc, CameraId, HudResolution, RenderPlan, Resolution, Scale, Viewport};
use game::{Color, DrawItem, DrawList, Space, View};
use render::capture::Capturer;
use render::draw_list::camera_for_view;
use render::plan::{listener_camera, pointer_camera};
use render::present::Camera;
use render::readback::RgbaImage;

const SCENE: [u32; 2] = [320, 180];
const THIRD: Fx = Fx(21627);

fn view(x: i32) -> View {
    View {
        center: WorldPos::from_units(Fx::from_int(x), Fx::ZERO),
        half_height: Fx::from_int(9),
    }
}

fn scene(hud: bool) -> DrawList {
    let mut list = DrawList::default();
    let colors = [Color::Red, Color::Green, Color::Blue, Color::White];
    for (i, c) in colors.into_iter().enumerate() {
        let i = i as i32;
        let disc = DrawItem::Circle {
            center: WorldPos::from_units(
                Fx::from_int(-10 + 7 * i) + THIRD,
                Fx::from_int(4 - 3 * i) + THIRD,
            ),
            radius: Fx::from_int(3),
            color: c,
        };
        list.push(i as u32 + 1, false, disc);
    }
    if hud {
        let bar = DrawItem::Rect {
            center: WorldPos::from_units(Fx::from_int(640), Fx::from_int(60)),
            half: Vec2Fx::new(Fx::from_int(41), Fx::from_int(13)),
            color: Color::Yellow,
        };
        list.push_in(Space::Screen, 9, false, bar);
    }
    list
}

fn capture(list: &DrawList, plan: &RenderPlan, size: [u32; 2]) -> RgbaImage {
    let frame =
        render::compose::GameFrame::still(list, plan, view(0), Some(Color::Dim), 255, 1, 60);
    let mut capturer = Capturer::new().expect("gpu");
    let (image, report) = capturer.capture_frame(&frame, size).unwrap();
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    image
}

fn fixed(hud: HudResolution) -> RenderPlan {
    let mut plan = RenderPlan::default();
    plan.resolution(Resolution::Fixed {
        size: [320, 180],
        scale: Scale::Integer,
        hud,
    });
    plan
}

/// One camera on the game view, so the reference draws through the composer like the fixed scene.
fn native() -> RenderPlan {
    let mut plan = RenderPlan::default();
    plan.camera(CameraId(0), CameraDesc::new(view(0)));
    plan
}

fn units(p: WorldPos) -> [f64; 2] {
    [0, 1].map(|i| f64::from(p.chunk[i]) * 1024.0 + f64::from(p.local[i].0) / 65536.0)
}

fn same_point(a: Option<WorldPos>, b: Option<WorldPos>, at: &str) {
    let (a, b) = (units(a.unwrap()), units(b.unwrap()));
    let near = (a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3;
    assert!(near, "{at}: {a:?} vs {b:?}");
}

#[test]
fn fixed_resolution_upscales_by_whole_pixels() {
    let dim = Color::Dim.srgb();
    let bars = [dim[0], dim[1], dim[2], 255];
    let with_hud = capture(&scene(true), &native(), SCENE);
    let world = capture(&scene(false), &native(), SCENE);
    let scene_camera = camera_for_view(&view(0), 16.0 / 9.0);
    for (out, origin) in [([1280, 720], [0, 0]), ([1366, 768], [43, 24])] {
        // The HUD in the scene: the whole picture is upscaled.
        let image = capture(&scene(true), &fixed(HudResolution::Fixed), out);
        // The HUD at the output's size, over the upscaled world.
        let native_hud = capture(&scene(true), &fixed(HudResolution::Native), out);
        let hud_only = capture(
            &scene(true),
            &{
                let mut p = RenderPlan::default();
                p.camera(CameraId(0), CameraDesc::new(view(0)).layers(100..=100));
                p
            },
            out,
        );
        let hud_background = hud_only.pixel(0, 0);
        for y in 0..out[1] {
            for x in 0..out[0] {
                let inside =
                    x >= origin[0] && y >= origin[1] && x < origin[0] + 1280 && y < origin[1] + 720;
                let texel = [
                    (x.wrapping_sub(origin[0])) / 4,
                    (y.wrapping_sub(origin[1])) / 4,
                ];
                let want = if inside {
                    with_hud.pixel(texel[0], texel[1])
                } else {
                    bars
                };
                assert_eq!(image.pixel(x, y), want, "fixed HUD at {x},{y} of {out:?}");
                let hud = hud_only.pixel(x, y);
                let want = match (hud != hud_background, inside) {
                    (true, _) => hud,
                    (false, true) => world.pixel(texel[0], texel[1]),
                    (false, false) => bars,
                };
                assert_eq!(
                    native_hud.pixel(x, y),
                    want,
                    "native HUD at {x},{y} of {out:?}"
                );
            }
        }
        let pointer = pointer_camera(&fixed(HudResolution::Fixed), &view(0), out);
        for (tx, ty) in [(0, 0), (17, 140), (160, 90), (319, 179)] {
            let window = [
                (origin[0] + 4 * tx + 2) as f32,
                (origin[1] + 4 * ty + 2) as f32,
            ];
            let world_at = scene_camera.screen_to_world([tx as f32 + 0.5, ty as f32 + 0.5], SCENE);
            same_point(
                pointer.screen_to_world(window, out),
                world_at,
                &format!("texel {tx},{ty}"),
            );
        }
    }

    // Split screen: the pointer follows the right camera, flagged, and the listener the left one, flagged.
    let mut plan = RenderPlan::default();
    plan.camera(
        CameraId(0),
        CameraDesc::new(view(-30))
            .viewport(Viewport::LEFT_HALF)
            .listener(),
    );
    plan.camera(
        CameraId(1),
        CameraDesc::new(view(30))
            .viewport(Viewport::RIGHT_HALF)
            .pointer(),
    );
    let out = [1280, 720];
    let right: Camera = camera_for_view(&view(30), 640.0 / 720.0);
    let pointer = pointer_camera(&plan, &view(0), out);
    for (x, y) in [(640.5, 0.5), (900.0, 300.0), (1279.5, 719.5)] {
        let want = right.screen_to_world([x - 640.0, y], [640, 720]);
        same_point(
            pointer.screen_to_world([x, y], out),
            want,
            &format!("window {x},{y}"),
        );
    }
    assert_eq!(
        listener_camera(&plan, &view(0), out),
        camera_for_view(&view(-30), 640.0 / 720.0)
    );
    // No cameras and a native resolution: the game view over the whole window, as before.
    let plain = RenderPlan::default();
    assert_eq!(
        pointer_camera(&plain, &view(5), out),
        camera_for_view(&view(5), 16.0 / 9.0)
    );
    assert_eq!(
        listener_camera(&plain, &view(5), out),
        camera_for_view(&view(5), 16.0 / 9.0)
    );
}
