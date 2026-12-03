//! The windowed runner: fixed simulation ticks, interpolated drawing, keyboard input and frame times in the title.

use crate::bench_frames::{BenchCounter, BenchStep, report_json, with_time_ratio};
use crate::cli::{CameraMode, RunArgs, ThreadMode};
use crate::clock::{TickClock, WINDOWED_MAX_TICKS, time_ratio};
use crate::gfx::Gfx;
use crate::keys::Keys;
use crate::sim_thread::{Draw, SimThread, TickScheduler, batch_inputs};
use crate::stats::{FrameStats, WINDOW, format_title, speed_note};
use crate::view::lerp_pos;
use anyhow::Context;
use fixed::WorldPos;
use render::from_sim::build_instances_from;
use render::instance::SpriteInstance;
use render::present::Camera;
use sim::{CpuSim, Resolved, STATE_ALIVE, Scenario, Simulator, Threads};
use std::sync::Arc;
use std::time::Duration;
use web_time::Instant;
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
    /// The simulator while it is home; `None` while a batch runs on the sim thread.
    sim: Option<CpuSim>,
    thread: SimThread,
    sched: TickScheduler,
    /// The player position before the most recent tick; the horde's is `CpuSim::prev_horde()`.
    prev_player: WorldPos,
    /// The camera of the last built instances, used again while a batch runs.
    last_camera: Option<Camera>,
    alive: usize,
    clock: TickClock,
    /// The real and dropped totals when the benchmark started measuring.
    bench_start: (u64, u64),
    /// The real and dropped totals at the start of the title's speed window, and the last speed measured.
    speed: (u64, u64, f64),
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
    /// The inputs for the next `n` ticks of `sim`.
    fn inputs(&self, sim: &CpuSim, n: u32) -> Vec<[i8; 2]> {
        let held = self.keys.override_input().filter(|_| !self.args.scripted);
        batch_inputs(&self.scenario, held, sim.tick_index(), n)
    }

    /// Wall time dropped so far, by the clock's cap and by the scheduler's.
    fn dropped_ns(&self) -> u64 {
        let step = u64::try_from(self.tick_period.as_nanos()).unwrap_or(u64::MAX);
        let sched = u64::from(self.sched.dropped()).saturating_mul(step);
        self.clock.dropped_ns().saturating_add(sched)
    }

    /// Takes back the simulator if its batch is done, recording the batch's tick times.
    fn collect(&mut self) {
        if self.sim.is_some() {
            return;
        }
        let Some(done) = self.thread.try_collect() else {
            return;
        };
        for &(_, spent) in &done.ticks {
            self.tick_stats
                .record(u64::try_from(spent.as_nanos()).unwrap_or(u64::MAX));
            self.last_tick_ms = spent.as_secs_f64() * 1e3;
        }
        self.prev_player = done.prev_player;
        self.sim = Some(done.sim);
    }

    /// Runs the ticks that are due and draws one frame.
    fn frame(&mut self, el: &ActiveEventLoop) {
        let now = Instant::now();
        let elapsed_ns =
            u64::try_from(now.duration_since(self.last_frame).as_nanos()).unwrap_or(u64::MAX);
        self.last_frame = now;
        let (ticks, frac) = self.clock.advance(elapsed_ns);
        self.collect();
        let plan = self.sched.plan(ticks, self.paused, self.sim.is_some());
        let t = if self.paused { 1.0 } else { frac };
        let drawn = self.draw(plan.draw, t);
        if plan.dispatch > 0
            && let Some(sim) = self.sim.take()
        {
            let inputs = self.inputs(&sim, plan.dispatch);
            self.thread.dispatch(sim, inputs);
        }
        let presented = match drawn {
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
        el.set_control_flow(
            self.gfx
                .as_ref()
                .map_or(ControlFlow::Poll, |g| g.idle_flow(now, self.tick_period)),
        );
        if let Some(b) = self.bench.as_mut() {
            match b.counter.on_frame(presented) {
                BenchStep::Skipped => return,
                BenchStep::StartMeasuring => {
                    self.stats = FrameStats::with_window(b.counter.frames() as usize);
                    self.tick_stats = FrameStats::with_window(usize::MAX);
                    self.bench_start = (self.clock.real_ns(), self.dropped_ns());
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
            let (real0, dropped0) = self.bench_start;
            let ratio = time_ratio(self.clock.real_ns() - real0, self.dropped_ns() - dropped0);
            let report = report_json(&b.label, &mode, g.size, &frame, &tick, b.sim);
            let report = with_time_ratio(report, ratio);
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

    /// Draws one frame, building new instances only for `Draw::Rebuild` with the simulator home; returns whether a
    /// frame was presented.
    fn draw(&mut self, draw: Draw, t: f32) -> anyhow::Result<bool> {
        let Some(g) = self.gfx.as_mut() else {
            return Ok(false);
        };
        if g.size.contains(&0) {
            return Ok(false);
        }
        if let (Draw::Rebuild, Some(sim)) = (draw, self.sim.as_ref()) {
            let aspect = g.size[0] as f32 / g.size[1] as f32;
            let curr = sim.world();
            let camera = match self.camera {
                CameraMode::Arena => Camera::fit_arena(&self.resolved, aspect),
                CameraMode::Follow => Camera::follow(
                    lerp_pos(self.prev_player, curr.player.pos, t),
                    FOLLOW_HALF_HEIGHT,
                    aspect,
                ),
            };
            let prev = sim.prev_horde();
            build_instances_from(
                prev,
                self.prev_player,
                curr,
                t,
                &camera,
                &mut self.instances,
            );
            self.last_camera = Some(camera);
        }
        match &self.last_camera {
            Some(camera) => g.present(camera, &self.instances),
            None => Ok(false),
        }
    }

    fn update_title(&mut self) {
        if let Some(sim) = &self.sim {
            let state = &sim.world().horde.state;
            self.alive = state.iter().filter(|&&s| s == STATE_ALIVE).count();
        }
        let (real, dropped) = (self.clock.real_ns(), self.dropped_ns());
        if real - self.speed.0 >= 1_000_000_000 {
            self.speed = (
                real,
                dropped,
                time_ratio(real - self.speed.0, dropped - self.speed.1),
            );
        }
        let Some(g) = &self.gfx else { return };
        let alive = self.alive;
        let s = self.stats.summary();
        let title = format_title(
            alive,
            s.median_ns,
            s.p99_ns,
            self.last_tick_ms,
            self.camera.name(),
        );
        g.window.set_title(&(title + &speed_note(self.speed.2)));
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
        prev_player: sim.world().player.pos,
        thread: SimThread::spawn(),
        sched: TickScheduler::new(WINDOWED_MAX_TICKS),
        last_camera: None,
        alive: 0,
        speed: (0, 0, 1.0),
        clock: TickClock::with_max_ticks(resolved.tick_rate, WINDOWED_MAX_TICKS),
        bench_start: (0, 0),
        args,
        scenario,
        resolved,
        sim: Some(sim),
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
