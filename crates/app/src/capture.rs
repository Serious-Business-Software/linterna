//! Headless capture: simulate to a tick and render one frame offscreen, with no window.

use crate::cli::{CameraMode, CaptureArgs, ThreadMode};
use crate::runner::FOLLOW_HALF_HEIGHT;
use anyhow::Context;
use fixed::StateHash;
use render::from_sim::build_instances;
use render::gpu::Gpu;
use render::pipeline::{OFFSCREEN_FORMAT, SpriteRenderer, render_offscreen};
use render::present::Camera;
use render::readback::RgbaImage;
use sim::{CpuSim, STATE_ALIVE, Scenario, Simulator, Threads, run};

pub struct CaptureInfo {
    pub tick: u32,
    pub hash: StateHash,
    pub alive: usize,
}

impl CaptureInfo {
    /// `{"tick", "hash" (16 hex digits), "path", "alive"}`.
    pub fn to_json(&self, path: &str) -> serde_json::Value {
        let hash = format!("{:08x}{:08x}", self.hash.a, self.hash.b);
        serde_json::json!({"tick": self.tick, "hash": hash, "path": path, "alive": self.alive})
    }
}

/// Bytes per pixel row of the readback buffer, padded to the copy alignment.
const ROW_ALIGN: u64 = 256;

/// Fails with a clear message when `size` is more than the GPU can render or read back.
pub fn check_size(
    size: [u32; 2],
    max_texture_dimension: u32,
    max_buffer_bytes: u64,
) -> anyhow::Result<()> {
    anyhow::ensure!(
        size.iter().all(|&n| n <= max_texture_dimension),
        "capture size {}x{} is larger than this GPU's maximum texture size of {max_texture_dimension}",
        size[0],
        size[1]
    );
    let row = (u64::from(size[0]) * 4).div_ceil(ROW_ALIGN) * ROW_ALIGN;
    let bytes = row * u64::from(size[1]);
    anyhow::ensure!(
        bytes <= max_buffer_bytes,
        "capture size {}x{} needs a {bytes} byte readback buffer, more than this GPU's maximum of {max_buffer_bytes}",
        size[0],
        size[1]
    );
    Ok(())
}

/// Simulates `scenario` to `tick` and renders that state at `size`.
pub fn capture(
    scenario: &Scenario,
    tick: u32,
    size: [u32; 2],
    camera: CameraMode,
    threads: Threads,
) -> anyhow::Result<(RgbaImage, CaptureInfo)> {
    let resolved = scenario.validate()?;
    let gpu = Gpu::new_headless()?;
    let limits = gpu.device.limits();
    check_size(
        size,
        limits.max_texture_dimension_2d,
        limits.max_buffer_size,
    )?;
    let mut sim = CpuSim::new(&resolved, threads);
    run(&mut sim, scenario, tick);
    let world = sim.world();
    let aspect = size[0] as f32 / size[1] as f32;
    let camera = match camera {
        CameraMode::Arena => Camera::fit_arena(&resolved, aspect),
        CameraMode::Follow => Camera::follow(world.player.pos, FOLLOW_HALF_HEIGHT, aspect),
    };
    let mut instances = Vec::new();
    build_instances(world, world, 1.0, &camera, &mut instances);
    let mut renderer = SpriteRenderer::new(&gpu, OFFSCREEN_FORMAT);
    let image = render_offscreen(&gpu, &mut renderer, size, &camera, &instances)?;
    let alive = world
        .horde
        .state
        .iter()
        .filter(|&&s| s == STATE_ALIVE)
        .count();
    let info = CaptureInfo {
        tick,
        hash: sim.state_hash(),
        alive,
    };
    Ok((image, info))
}

/// The `app capture` command: writes the PNG and prints the JSON line.
pub fn run_capture(args: CaptureArgs) -> anyhow::Result<()> {
    let json = std::fs::read_to_string(&args.scenario)
        .with_context(|| format!("reading {}", args.scenario.display()))?;
    let scenario = sim::load_scenario(&json)?;
    let threads = match args.threads {
        ThreadMode::Single => Threads::Single,
        ThreadMode::Multi => Threads::Multi,
    };
    let (image, info) = capture(&scenario, args.tick, args.size, args.camera, threads)?;
    image.write_png(&args.out)?;
    println!("{}", info.to_json(&args.out.display().to_string()));
    Ok(())
}
