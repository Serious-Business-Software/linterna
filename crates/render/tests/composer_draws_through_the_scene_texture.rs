//! The composer (render contract, R-2): a legacy frame draws straight to the output, and a frame with a plan draws
//! into the scene texture and is copied out. One camera on the game's view draws the legacy pixels exactly, lights
//! and screen items included, and a camera in a viewport draws only inside it.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::render::{CameraDesc, CameraId, RenderPlan, Viewport};
use game::{Color, DrawItem, DrawList, Space, View};
use render::compare::{Class, check};
use render::compose::{Composer, FrameReport, GameFrame};
use render::gpu::Gpu;
use render::pipeline::OFFSCREEN_FORMAT;
use render::readback::{Readback, RgbaImage};

const SIZE: [u32; 2] = [320, 180];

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

fn view() -> View {
    View {
        center: pos(0, 0),
        half_height: Fx::from_int(9),
    }
}

/// World shapes and lights, and optionally a screen rectangle and number.
fn scene(screen: bool) -> DrawList {
    let mut list = DrawList::default();
    list.push(1, false, rect(0, 0, 20, 10, Color::White));
    list.push(2, false, rect(-6, 2, 3, 2, Color::Red));
    list.push(3, false, rect(5, -3, 2, 4, Color::Blue));
    // A third of a unit off the grid, so no pixel centre samples the disc exactly on a texel edge, where nearest
    // sampling is a tie that a viewport offset may break either way.
    let third = Fx(21627);
    list.push(
        4,
        false,
        DrawItem::Circle {
            center: WorldPos::from_units(Fx::from_int(2) + third, Fx::from_int(3) + third),
            radius: Fx::from_int(2),
            color: Color::Green,
        },
    );
    list.push(
        5,
        false,
        DrawItem::Light {
            center: pos(-4, 1),
            radius: Fx::from_int(6),
            color: Color::Orange,
            intensity: 255,
        },
    );
    if screen {
        list.push_in(Space::Screen, 6, false, rect(100, 60, 80, 30, Color::Cyan));
        let number = DrawItem::Number {
            pos: pos(640, 360),
            value: 42,
            digit_height: Fx::from_int(40),
            color: Color::Yellow,
        };
        list.push_in(Space::Screen, 7, false, number);
    }
    list
}

fn draw(
    gpu: &Gpu,
    composer: &mut Composer,
    frame: &GameFrame,
    size: [u32; 2],
) -> (RgbaImage, FrameReport) {
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: OFFSCREEN_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let output = texture.create_view(&Default::default());
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    let report = composer.draw(gpu, &mut encoder, &output, size, frame);
    let readback = Readback::new(gpu, size);
    readback.encode_copy(&mut encoder, &texture);
    gpu.queue.submit([encoder.finish()]);
    (readback.finish(gpu).unwrap(), report)
}

fn frame<'a>(list: &'a DrawList, plan: &'a RenderPlan, ambient: u8) -> GameFrame<'a> {
    GameFrame::still(list, plan, view(), Some(Color::Dim), ambient, 30, 60)
}

#[test]
fn one_camera_on_the_game_view_draws_the_legacy_pixels() {
    let gpu = Gpu::new_headless().expect("gpu");
    let mut composer = Composer::new(&gpu, OFFSCREEN_FORMAT, &[], None);
    let list = scene(true);
    let default = RenderPlan::default();
    let mut plan = RenderPlan::default();
    plan.camera(CameraId(0), CameraDesc::new(view()));
    for ambient in [255, 90] {
        let (legacy, report) = draw(&gpu, &mut composer, &frame(&list, &default, ambient), SIZE);
        assert!(report.legacy_path);
        let (composed, report) = draw(&gpu, &mut composer, &frame(&list, &plan, ambient), SIZE);
        assert!(!report.legacy_path, "a plan with a camera is not legacy");
        assert!(report.warnings.is_empty() && report.fallbacks.is_empty());
        check(&composed, &legacy, Class::Exact)
            .unwrap_or_else(|e| panic!("ambient {ambient}: {e}"));
        assert!(
            legacy.pixel(100, 70) != legacy.pixel(5, 5),
            "the capture shows the scene"
        );
    }
}

#[test]
fn a_camera_draws_only_inside_its_viewport() {
    let gpu = Gpu::new_headless().expect("gpu");
    let mut composer = Composer::new(&gpu, OFFSCREEN_FORMAT, &[], None);
    let list = scene(false);
    let default = RenderPlan::default();
    let empty = DrawList::default();
    let (background, _) = draw(&gpu, &mut composer, &frame(&empty, &default, 255), [1, 1]);
    let half = [SIZE[0] / 2, SIZE[1]];
    for ambient in [255, 90] {
        let (alone, _) = draw(&gpu, &mut composer, &frame(&list, &default, ambient), half);
        let mut plan = RenderPlan::default();
        let camera = CameraDesc::new(view()).viewport(Viewport::RIGHT_HALF);
        plan.camera(CameraId(3), camera);
        let (split, report) = draw(&gpu, &mut composer, &frame(&list, &plan, ambient), SIZE);
        assert!(!report.legacy_path && report.warnings.is_empty());
        let mut right = RgbaImage {
            width: half[0],
            height: half[1],
            pixels: Vec::new(),
        };
        for y in 0..SIZE[1] {
            for x in 0..SIZE[0] {
                let p = split.pixel(x, y);
                if x < half[0] {
                    assert_eq!(
                        p,
                        background.pixel(0, 0),
                        "({x}, {y}) is outside the viewport"
                    );
                } else {
                    right.pixels.extend_from_slice(&p);
                }
            }
        }
        check(&right, &alone, Class::Near).unwrap_or_else(|e| panic!("ambient {ambient}: {e}"));
    }
}
