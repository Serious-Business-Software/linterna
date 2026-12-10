//! The headless frame benchmark (render contract, conformance test 37): plan resolution of the largest plan the
//! limits allow, and each post pass drawn through a composer, timed by a clock the caller supplies (so it also runs
//! in a browser). It reports; the budgets are frozen as limits later. Also the switch for Local tests.

use crate::compose::{Composer, GameFrame};
use crate::gpu::Gpu;
use crate::pipeline::OFFSCREEN_FORMAT;
use crate::plan::{BackendKind, DeviceCaps, resolve};
use crate::pool::slot;
use fixed::{Fx, Vec2Fx, WorldPos};
use game::render::{
    CameraDesc, CameraId, ColorFilter, PostPass, PostStage, Quality, RenderPlan, TargetDesc,
    TargetId, Viewport,
};
use game::{Color, DrawItem, DrawList, Rgba, View};

/// The variable that turns Local tests on: they need this Mac's GPU or a browser, so the gate leaves it unset and
/// they skip themselves there.
pub const LOCAL_ENV: &str = "LINTERNA_LOCAL_TESTS";

/// Whether Local tests run: `LOCAL_ENV` set to anything but empty or `0`.
pub fn local() -> bool {
    std::env::var(LOCAL_ENV).is_ok_and(|v| !v.is_empty() && v != "0")
}

/// One timed case: the median time of a whole frame, and of the pass alone (the frame less the `scene` case's).
#[derive(Clone, Debug, PartialEq)]
pub struct Timing {
    pub name: &'static str,
    pub frame_ms: f64,
    pub pass_ms: f64,
}

fn view() -> View {
    View {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half_height: Fx::from_int(9),
    }
}

/// One of each built-in post pass but the LUT (which needs a sprite frame), with mid-range parameters.
pub fn every_builtin() -> Vec<PostPass> {
    let half = Fx::ratio(1, 2);
    vec![
        PostPass::Vignette {
            strength: 160,
            radius: Fx::ratio(3, 4),
            color: Rgba::rgb(0, 0, 0),
        },
        PostPass::Pixelate { cell: 2 },
        PostPass::Chromatic {
            offset: Fx::from_int(1),
        },
        PostPass::Grade {
            exposure: Fx::ratio(1, 4),
            contrast: Fx::ratio(9, 8),
            saturation: Fx::ratio(3, 4),
            tint: Rgba::rgb(255, 240, 220),
        },
        PostPass::Crt {
            curvature: half,
            scanlines: 100,
            mask: 60,
        },
        PostPass::Bloom {
            threshold: 160,
            intensity: Fx::from_int(1),
            radius: 128,
        },
        PostPass::ColorFilter {
            filter: ColorFilter::Deuteranopia,
            strength: 255,
        },
    ]
}

/// The benchmark's cases, in order: the plain scene, each single pass on the World stage, and the retro chain
/// (bloom, grade, vignette, CRT).
pub fn cases() -> Vec<(&'static str, Vec<PostPass>)> {
    let all = every_builtin();
    let one = |i: usize| vec![all[i].clone()];
    let retro = vec![
        all[5].clone(),
        all[3].clone(),
        all[0].clone(),
        all[4].clone(),
    ];
    vec![
        ("scene", vec![]),
        ("vignette", one(0)),
        ("pixelate", one(1)),
        ("chromatic", one(2)),
        ("grade", one(3)),
        ("crt", one(4)),
        ("bloom", one(5)),
        ("filter", one(6)),
        ("retro", retro),
    ]
}

/// The largest plan the limits allow: four cameras with four passes each, eight targets with four passes each
/// and eight passes in each main stage.
pub fn maximum_plan() -> RenderPlan {
    let mut plan = RenderPlan::default();
    let passes = every_builtin();
    let pass = |k: usize| passes[k % passes.len()].clone();
    for id in 0..8u16 {
        let mut desc = TargetDesc::new([256, 256], view());
        for k in 0..4 {
            desc = desc.post(pass(k + usize::from(id)));
        }
        plan.target(TargetId(id), desc);
    }
    for id in 0..4u8 {
        let mut desc = CameraDesc::new(view()).viewport(Viewport::quadrant(id));
        for k in 0..4 {
            desc = desc.post(pass(k + usize::from(id)));
        }
        plan.camera(CameraId(id), desc);
    }
    for k in 0..8 {
        plan.post(PostStage::World, pass(k));
        plan.post(PostStage::Final, pass(k + 1));
    }
    plan
}

/// The mean time of one resolution of `maximum_plan` at 1920 by 1080, over `iterations`, in milliseconds by `now`.
pub fn plan_resolution_ms(iterations: u32, now: &dyn Fn() -> f64) -> f64 {
    let plan = maximum_plan();
    let caps = DeviceCaps {
        max_texture_side: 16384,
        float_render: true,
        backend: BackendKind::Metal,
    };
    let start = now();
    let mut passes = 0;
    for _ in 0..iterations {
        passes += resolve(&plan, [1920, 1080], &caps, Quality::Full)
            .0
            .passes()
            .len();
    }
    let ms = (now() - start) / f64::from(iterations.max(1));
    std::hint::black_box(passes);
    ms
}

/// A lit scene of bright rectangles, so bloom has something to spread.
fn scene() -> DrawList {
    let mut list = DrawList::default();
    let colors = [Color::White, Color::Yellow, Color::Cyan, Color::Red];
    for k in 0..64i32 {
        let center =
            WorldPos::from_units(Fx::from_int(k % 16 * 2 - 15), Fx::from_int(k / 16 * 4 - 6));
        let half = Vec2Fx::new(Fx::ratio(3, 4), Fx::from_int(1));
        let color = colors[(k % 4) as usize];
        list.push(
            k as u32,
            false,
            DrawItem::Rect {
                center,
                half,
                color,
            },
        );
    }
    list
}

/// Draws each of `cases` for `frames` frames at `size` through a composer at the device's default tier, waiting for
/// the GPU after each, and gives the median frame time and the pass time (less the `scene` case's). Every case is
/// drawn ten times first, so pipelines and pool textures exist before any is timed.
pub fn pass_timings(gpu: &Gpu, size: [u32; 2], frames: u32, now: &dyn Fn() -> f64) -> Vec<Timing> {
    let mut composer = Composer::new(gpu, OFFSCREEN_FORMAT, &[], None);
    let out = slot(gpu, size);
    let list = scene();
    let plans: Vec<(&'static str, RenderPlan)> = cases()
        .into_iter()
        .map(|(name, passes)| {
            let mut plan = RenderPlan::default();
            plan.camera(CameraId(0), CameraDesc::new(view()));
            for p in passes {
                plan.post(PostStage::World, p);
            }
            (name, plan)
        })
        .collect();
    let mut draw = |plan: &RenderPlan| {
        let start = now();
        let frame = GameFrame::still(&list, plan, view(), Some(Color::Dim), 200, 30, 60);
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        composer.draw(gpu, &mut enc, &out.view, size, &frame);
        gpu.queue.submit([enc.finish()]);
        let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
        now() - start
    };
    for (_, plan) in &plans {
        for _ in 0..10 {
            draw(plan);
        }
    }
    let mut timings: Vec<Timing> = Vec::new();
    for (name, plan) in &plans {
        let mut samples: Vec<f64> = (0..frames.max(1)).map(|_| draw(plan)).collect();
        samples.sort_by(f64::total_cmp);
        let frame_ms = samples[samples.len() / 2];
        let base = timings.first().map_or(frame_ms, |t| t.frame_ms);
        timings.push(Timing {
            name,
            frame_ms,
            pass_ms: frame_ms - base,
        });
    }
    timings
}
