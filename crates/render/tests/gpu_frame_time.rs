//! A composer can time the GPU's work on each frame, without waiting for it and without changing the picture.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::render::{CameraDesc, CameraId, RenderPlan};
use game::{Color, DrawItem, DrawList, View};
use render::compose::{Composer, GameFrame};
use render::gpu::Gpu;
use render::gpu_time::{busy_ticks, features};
use render::pipeline::OFFSCREEN_FORMAT;

const SIZE: [u32; 2] = [64, 64];

fn draw(composer: &mut Composer, gpu: &Gpu, plan: &RenderPlan) {
    let view = View {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half_height: Fx::from_int(9),
    };
    let mut list = DrawList::default();
    let item = DrawItem::Rect {
        center: view.center,
        half: Vec2Fx::new(Fx::from_int(4), Fx::from_int(4)),
        color: Color::White,
    };
    list.push(1, false, item);
    let target = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: SIZE[0],
            height: SIZE[1],
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: OFFSCREEN_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let frame = GameFrame::still(&list, plan, view, Some(Color::Dim), 200, 1, 60);
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    composer.draw(
        gpu,
        &mut enc,
        &target.create_view(&Default::default()),
        SIZE,
        &frame,
    );
    gpu.queue.submit([enc.finish()]);
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
}

fn composed() -> RenderPlan {
    let mut plan = RenderPlan::default();
    let view = View {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half_height: Fx::from_int(9),
    };
    plan.camera(CameraId(0), CameraDesc::new(view));
    plan
}

#[test]
fn every_composed_frame_is_timed_where_the_gpu_has_timestamps() {
    let gpu = Gpu::new_headless_timed().expect("gpu");
    let mut composer = Composer::new(&gpu, OFFSCREEN_FORMAT, &[], None);
    composer.time_frames(&gpu);
    let plan = composed();
    let mut times = Vec::new();
    let mut timed = false;
    for _ in 0..20 {
        draw(&mut composer, &gpu, &plan);
        timed = composer.take_gpu_times(&gpu, &mut times);
    }
    assert_eq!(timed, !features(gpu.device.features()).is_empty());
    if timed {
        // Each frame was waited for, but its time is read over the next calls.
        for _ in 0..4 {
            let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
            composer.take_gpu_times(&gpu, &mut times);
        }
        assert_eq!(times.len(), 20, "{times:?}");
        assert!(
            times.iter().all(|&t| t > 0 && t < 10_000_000_000),
            "{times:?}"
        );
    }
}

#[test]
fn nothing_is_timed_unless_asked_or_on_the_plain_path() {
    let gpu = Gpu::new_headless_timed().expect("gpu");
    let mut composer = Composer::new(&gpu, OFFSCREEN_FORMAT, &[], None);
    let mut times = Vec::new();
    draw(&mut composer, &gpu, &composed());
    assert!(!composer.take_gpu_times(&gpu, &mut times));
    composer.time_frames(&gpu);
    draw(&mut composer, &gpu, &RenderPlan::default());
    composer.take_gpu_times(&gpu, &mut times);
    assert!(times.is_empty());
}

#[test]
fn a_frame_does_not_pay_for_the_one_before_it() {
    assert_eq!(busy_ticks(100, 250, 0), 150);
    // It started at 100, while the frame before it was being drawn until 180.
    assert_eq!(busy_ticks(100, 250, 180), 70);
    assert_eq!(busy_ticks(100, 90, 0), 0);
}
