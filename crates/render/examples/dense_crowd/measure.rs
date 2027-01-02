//! What a frame costs.

use fixed::{Fx, WorldPos};
use game::d3::DrawList3d;
use game::render::{Quality, RenderPlan};
use game::{DrawList, View};
use render::compose::{Composer, GameFrame};
use render::d3::ViewStats3d;
use render::gpu::Gpu;
use std::time::Instant;

/// Frames that only warm up: uploads, pipelines and clock speeds.
const WARM: usize = 30;
/// Frames that the graphics card may be behind, as in a window.
const BEHIND: usize = 2;

/// Milliseconds: the middle, and what 19 of 20 frames are below.
fn spread(mut all: Vec<f64>) -> [f64; 2] {
    all.sort_by(f64::total_cmp);
    [2, 20].map(|n| {
        let at = if n == 2 {
            all.len() / 2
        } else {
            all.len() - all.len().div_ceil(n)
        };
        all.get(at).copied().unwrap_or(f64::NAN)
    })
}

pub struct Cost {
    pub stats: ViewStats3d,
    /// For the processor to list and submit a frame, for the graphics card, and from one frame to the next.
    pub cpu: [f64; 2],
    pub gpu: [f64; 2],
    pub frame: [f64; 2],
}

pub fn measure(
    gpu: &Gpu,
    size: [u32; 2],
    frames: usize,
    scene: &dyn Fn(usize) -> DrawList3d,
) -> Cost {
    let format = render::pipeline::OFFSCREEN_FORMAT;
    let mut composer = Composer::new(gpu, format, &[], Some(Quality::Full));
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("measured"),
        size: wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let target = texture.create_view(&Default::default());
    // Made before, so that posing does not count as drawing.
    let lists: Vec<_> = (0..60).map(scene).collect();
    composer.time_frames(gpu);
    let (mut cpu, mut whole, mut times) = (Vec::new(), Vec::new(), Vec::new());
    let (mut sent, mut stats) = (Vec::new(), ViewStats3d::default());
    let (plan, flat) = (RenderPlan::default(), DrawList::default());
    let view = View {
        center: WorldPos::default(),
        half_height: Fx::from_int(10),
    };
    let mut last = Instant::now();
    for i in 0..WARM + frames {
        let list = &lists[i % lists.len()];
        let start = Instant::now();
        let frame = GameFrame::still_3d(&flat, list, &plan, view, None, 255, 0, 60);
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        composer.draw(gpu, &mut encoder, &target, size, &frame);
        sent.push(gpu.queue.submit([encoder.finish()]));
        let took = start.elapsed().as_secs_f64() * 1e3;
        if let Some(before) = i.checked_sub(BEHIND) {
            let _ = gpu.device.poll(wgpu::PollType::Wait {
                submission_index: Some(sent[before].clone()),
                timeout: None,
            });
        }
        let now = Instant::now();
        let all = now.duration_since(last).as_secs_f64() * 1e3;
        last = now;
        if i == WARM {
            composer.take_gpu_times(gpu, &mut times);
            times.clear();
        }
        if i >= WARM {
            cpu.push(took);
            whole.push(all);
            composer.take_gpu_times(gpu, &mut times);
            stats = composer.d3().view_stats();
        }
    }
    Cost {
        stats,
        cpu: spread(cpu),
        gpu: spread(times.iter().map(|&t| t as f64 / 1e6).collect()),
        frame: spread(whole),
    }
}
