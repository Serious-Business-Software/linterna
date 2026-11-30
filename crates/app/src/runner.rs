//! The windowed runner: fixed simulation ticks, interpolated drawing, keyboard input and frame times in the title.

use crate::bench_frames::{BenchCounter, BenchStep, report_json};
use crate::cli::{CameraMode, RunArgs, ThreadMode};
use crate::clock::TickClock;
use crate::gfx::Gfx;
use crate::keys::Keys;
use crate::stats::{FrameStats, WINDOW, format_title};
use crate::view::{copy_world, lerp_pos};
use anyhow::Context;
use render::from_sim::build_instances;
use render::instance::SpriteInstance;
use render::pipeline::CLEAR_COLOR;
use render::present::Camera;
use sim::{CpuSim, Resolved, STATE_ALIVE, Scenario, Simulator, Threads, World};
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Fullscreen, Window, WindowId};

/// Frames between title updates.
const TITLE_EVERY: u64 = 30;
/// How long `bench-frames` waits for a first or next presentable frame (a full-screen window starts occluded).
const BENCH_STALL: Duration = Duration::from_secs(30);
/// Half the visible height of the follow camera, in world units.
pub const FOLLOW_HALF_HEIGHT: f32 = 60.0;

pub use crate::keys::held_input;

/// Settings for `bench-frames`: measure `frames` frames after `warmup` discarded ones, full screen.
pub struct Bench {
    pub counter: BenchCounter,
    pub label: String,
    pub sim: &'static str,
}

struct Runner {
    bench: Option<Bench>,
    tick_stats: FrameStats,
    args: RunArgs,
    scenario: Scenario,
    resolved: Resolved,
    sim: CpuSim,
    /// The world before the most recent tick; the drawn state interpolates from it to the simulator's world.
    prev: World,
    clock: TickClock,
    stats: FrameStats,
    gfx: Option<Gfx>,
    keys: Keys,
    /// Time between ticks, used to sleep until the next one while nothing can be drawn.
    tick_period: Duration,
    paused: bool,
    camera: CameraMode,
    last_frame: Instant,
    last_presented: Instant,
    last_tick_ms: f64,
    frames: u64,
    instances: Vec<SpriteInstance>,
    error: Option<anyhow::Error>,
}

impl Runner {
    fn input(&self) -> [i8; 2] {
        match self.keys.override_input() {
            Some(held) if !self.args.scripted => held,
            _ => self.scenario.input_at(self.sim.tick_index()),
        }
    }

    /// Runs the ticks that are due and draws one frame.
    fn frame(&mut self, el: &ActiveEventLoop) {
        let now = Instant::now();
        let elapsed_ns =
            u64::try_from(now.duration_since(self.last_frame).as_nanos()).unwrap_or(u64::MAX);
        self.last_frame = now;
        let (ticks, frac) = self.clock.advance(elapsed_ns);
        if !self.paused {
            for i in 0..ticks {
                if i + 1 == ticks {
                    copy_world(&mut self.prev, self.sim.world());
                }
                let start = Instant::now();
                self.sim.tick(self.input());
                let spent = start.elapsed();
                self.tick_stats
                    .record(u64::try_from(spent.as_nanos()).unwrap_or(u64::MAX));
                self.last_tick_ms = spent.as_secs_f64() * 1e3;
            }
        }
        let t = if self.paused { 1.0 } else { frac };
        let presented = match self.draw(t) {
            Ok(p) => p,
            Err(e) => {
                self.error = Some(e);
                el.exit();
                return;
            }
        };
        if presented {
            self.stats.record(elapsed_ns);
            self.last_presented = now;
        } else if self.bench.is_some() && now.duration_since(self.last_presented) > BENCH_STALL {
            self.error = Some(anyhow::anyhow!(
                "no frame could be presented for 30 s (is the display on and unlocked?)"
            ));
            el.exit();
            return;
        }
        let hidden = self.gfx.as_ref().is_some_and(|g| g.size.contains(&0));
        el.set_control_flow(if hidden {
            ControlFlow::WaitUntil(now + self.tick_period)
        } else {
            ControlFlow::Poll
        });
        if let Some(b) = self.bench.as_mut() {
            match b.counter.on_frame(presented) {
                BenchStep::Skipped => return,
                BenchStep::StartMeasuring => {
                    self.stats = FrameStats::with_window(b.counter.frames() as usize);
                    self.tick_stats = FrameStats::with_window(usize::MAX);
                }
                BenchStep::Done => {
                    self.print_bench_report();
                    el.exit();
                    return;
                }
                _ => {}
            }
        }
        self.frames += 1;
        if self.frames.is_multiple_of(TITLE_EVERY) {
            self.update_title();
        }
        if self
            .args
            .exit_after_frames
            .is_some_and(|n| self.frames >= u64::from(n))
        {
            println!("frames {} {}", self.frames, self.stats.summary().describe());
            el.exit();
        }
    }

    fn print_bench_report(&self) {
        if let (Some(b), Some(g)) = (&self.bench, &self.gfx) {
            let mode = format!("{:?}", g.config.present_mode);
            let (frame, tick) = (self.stats.summary(), self.tick_stats.summary());
            let report = report_json(&b.label, &mode, g.size, &frame, &tick, b.sim);
            println!("{report}");
        }
    }

    /// Escape or closing the window: in a benchmark that is a failure, since no report was printed.
    fn quit(&mut self, el: &ActiveEventLoop) {
        if let Some(b) = self.bench.as_ref().filter(|b| !b.counter.is_done()) {
            let (done, target) = (b.counter.presented(), b.counter.target());
            self.error = Some(anyhow::anyhow!(
                "benchmark aborted after {done} of {target} frames"
            ));
        }
        el.exit();
    }

    /// Draws one frame; returns whether a frame was presented.
    fn draw(&mut self, t: f32) -> anyhow::Result<bool> {
        let Some(g) = self.gfx.as_mut() else {
            return Ok(false);
        };
        if g.size.contains(&0) {
            return Ok(false);
        }
        let aspect = g.size[0] as f32 / g.size[1] as f32;
        let curr = self.sim.world();
        let camera = match self.camera {
            CameraMode::Arena => Camera::fit_arena(&self.resolved, aspect),
            CameraMode::Follow => Camera::follow(
                lerp_pos(self.prev.player.pos, curr.player.pos, t),
                FOLLOW_HALF_HEIGHT,
                aspect,
            ),
        };
        let (frame, suboptimal) = match g.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(f) => (f, false),
            wgpu::CurrentSurfaceTexture::Suboptimal(f) => (f, true),
            wgpu::CurrentSurfaceTexture::Outdated => {
                g.surface.configure(&g.gpu.device, &g.config);
                return Ok(false);
            }
            wgpu::CurrentSurfaceTexture::Lost => {
                g.recreate_surface()?;
                return Ok(false);
            }
            _ => {
                std::thread::sleep(Duration::from_millis(1));
                return Ok(false);
            }
        };
        g.lost.reset();
        build_instances(&self.prev, curr, t, &camera, &mut self.instances);
        let view = frame.texture.create_view(&Default::default());
        let mut encoder = g.gpu.device.create_command_encoder(&Default::default());
        g.renderer.draw(
            &g.gpu,
            &mut encoder,
            &view,
            &camera,
            &self.instances,
            CLEAR_COLOR,
        );
        g.gpu.queue.submit([encoder.finish()]);
        g.window.pre_present_notify();
        g.gpu.queue.present(frame);
        if suboptimal {
            g.surface.configure(&g.gpu.device, &g.config);
        }
        Ok(true)
    }

    fn update_title(&self) {
        let Some(g) = &self.gfx else { return };
        let alive = self
            .sim
            .world()
            .horde
            .state
            .iter()
            .filter(|&&s| s == STATE_ALIVE)
            .count();
        let s = self.stats.summary();
        g.window.set_title(&format_title(
            alive,
            s.median_ns,
            s.p99_ns,
            self.last_tick_ms,
            self.camera.name(),
        ));
    }

    fn key(&mut self, el: &ActiveEventLoop, code: KeyCode, down: bool, repeat: bool) {
        if self.keys.press(code, down) {
            return;
        }
        match code {
            KeyCode::KeyC if down && !repeat => {
                self.camera = match self.camera {
                    CameraMode::Arena => CameraMode::Follow,
                    CameraMode::Follow => CameraMode::Arena,
                }
            }
            KeyCode::Space if down && !repeat => self.paused = !self.paused,
            KeyCode::Escape if down => self.quit(el),
            _ => {}
        }
    }
}

impl ApplicationHandler for Runner {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.gfx.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("Linterna")
            .with_inner_size(LogicalSize::new(1512.0, 982.0))
            .with_resizable(true)
            .with_fullscreen(self.bench.as_ref().map(|_| Fullscreen::Borderless(None)));
        let made = el
            .create_window(attrs)
            .map_err(anyhow::Error::from)
            .and_then(|w| {
                let w = Arc::new(w);
                w.set_visible(true);
                w.focus_window();
                Gfx::new(w, self.args.uncapped)
            });
        match made {
            Ok(g) => {
                self.gfx = Some(g);
                self.last_frame = Instant::now();
                self.last_presented = self.last_frame;
            }
            Err(e) => {
                self.error = Some(e);
                el.exit();
            }
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => self.quit(el),
            WindowEvent::Resized(s) => {
                if let Some(g) = self.gfx.as_mut() {
                    g.resize([s.width, s.height]);
                }
            }
            WindowEvent::Focused(false) => self.keys.clear(),
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    self.key(el, code, event.state == ElementState::Pressed, event.repeat);
                }
            }
            _ => {}
        }
    }

    /// Runs a frame per loop turn, so ticks keep coming even while the window is minimized and gets no redraw events.
    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if self.gfx.is_some() {
            self.frame(el);
        }
    }
}

pub fn run(args: RunArgs) -> anyhow::Result<()> {
    run_with(args, None)
}

pub fn run_with(args: RunArgs, bench: Option<Bench>) -> anyhow::Result<()> {
    let json = std::fs::read_to_string(&args.scenario)
        .with_context(|| format!("reading {}", args.scenario.display()))?;
    let scenario = sim::load_scenario(&json)?;
    let resolved = scenario.validate()?;
    let threads = match args.threads {
        ThreadMode::Single => Threads::Single,
        ThreadMode::Multi => Threads::Multi,
    };
    let sim = CpuSim::new(&resolved, threads);
    let tick_period = Duration::from_nanos(1_000_000_000 / u64::from(resolved.tick_rate.max(1)));
    let now = Instant::now();
    let window = bench
        .as_ref()
        .map_or(WINDOW, |b| b.counter.frames() as usize);
    let mut runner = Runner {
        bench,
        tick_stats: FrameStats::with_window(window),
        camera: args.camera,
        prev: sim.world().clone(),
        clock: TickClock::new(resolved.tick_rate),
        args,
        scenario,
        resolved,
        sim,
        stats: FrameStats::with_window(window),
        gfx: None,
        keys: Keys::default(),
        tick_period,
        paused: false,
        last_frame: now,
        last_presented: now,
        last_tick_ms: 0.0,
        frames: 0,
        instances: Vec::new(),
        error: None,
    };
    let el = EventLoop::new()?;
    el.set_control_flow(ControlFlow::Poll);
    el.run_app(&mut runner)?;
    runner.error.map_or(Ok(()), Err)
}
