//! The windowed game runner: fixed ticks, interpolated drawing of the game's draw list, keyboard input.

use crate::clock::TickClock;
use crate::game_keys::GameKeys;
use crate::gfx::Gfx;
use crate::stats::{FrameStats, WINDOW};
use game::session::Session;
use game::{DrawList, Game};
use render::draw_list::{build_draw_list, camera_for_view};
use render::instance::SpriteInstance;
use std::sync::Arc;
use std::time::Duration;
use web_time::Instant;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

/// Frames between title updates.
const TITLE_EVERY: u64 = 30;

/// `<game>  <p1> : <p2>` when the state has `scores`, else just the game name.
pub fn title_text(name: &str, state: &serde_json::Value) -> String {
    match state["scores"].as_array().map(|s| s.as_slice()) {
        Some([a, b]) => format!("{name}  {a} : {b}"),
        _ => name.to_string(),
    }
}

struct GameRunner<G: Game> {
    session: Session<G>,
    clock: TickClock,
    /// Time between ticks, used to sleep until the next one while the window is minimized.
    tick_period: Duration,
    gfx: Option<Gfx>,
    keys: GameKeys,
    stats: FrameStats,
    prev: DrawList,
    curr: DrawList,
    instances: Vec<SpriteInstance>,
    last_frame: Instant,
    frames: u64,
    exit_after_frames: Option<u32>,
    error: Option<anyhow::Error>,
}

impl<G: Game> GameRunner<G> {
    fn frame(&mut self, el: &ActiveEventLoop) {
        let now = Instant::now();
        let elapsed_ns =
            u64::try_from(now.duration_since(self.last_frame).as_nanos()).unwrap_or(u64::MAX);
        self.last_frame = now;
        let (ticks, frac) = self.clock.advance(elapsed_ns);
        for _ in 0..ticks {
            self.session.step(&self.keys.inputs());
            std::mem::swap(&mut self.prev, &mut self.curr);
            self.curr.clear();
            G::draw(self.session.state(), &mut self.curr);
        }
        match self.draw(frac) {
            Ok(true) => self.stats.record(elapsed_ns),
            Ok(false) => {}
            Err(e) => {
                self.error = Some(e);
                el.exit();
                return;
            }
        }
        el.set_control_flow(
            self.gfx
                .as_ref()
                .map_or(ControlFlow::Poll, |g| g.idle_flow(now, self.tick_period)),
        );
        self.frames += 1;
        if self.frames.is_multiple_of(TITLE_EVERY) {
            self.update_title();
        }
        if self
            .exit_after_frames
            .is_some_and(|n| self.frames >= u64::from(n))
        {
            self.exit_after_frames = None;
            println!("frames {} {}", self.frames, self.stats.summary().describe());
            el.exit();
        }
    }

    fn draw(&mut self, t: f32) -> anyhow::Result<bool> {
        let Some(g) = self.gfx.as_mut() else {
            return Ok(false);
        };
        if g.is_hidden() {
            return Ok(false);
        }
        let camera = camera_for_view(&G::view(self.session.state()), g.aspect());
        build_draw_list(&self.prev, &self.curr, t, &camera, &mut self.instances);
        g.clear = render::pipeline::clear_color(G::background(self.session.state()));
        g.present(&camera, &self.instances)
    }

    fn update_title(&self) {
        let Some(g) = &self.gfx else { return };
        let state = self.session.state_json().unwrap_or_default();
        let s = self.stats.summary();
        let ms = |ns: u64| ns as f64 / 1e6;
        g.window.set_title(&format!(
            "{}  frame {:.1} / {:.1} ms",
            title_text(G::NAME, &state),
            ms(s.median_ns),
            ms(s.p99_ns)
        ));
    }
}

impl<G: Game> ApplicationHandler for GameRunner<G> {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.gfx.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title(G::NAME)
            .with_inner_size(LogicalSize::new(1280.0, 720.0))
            .with_resizable(true);
        let made = el
            .create_window(attrs)
            .map_err(anyhow::Error::from)
            .and_then(|w| {
                let w = Arc::new(w);
                w.set_visible(true);
                w.focus_window();
                Gfx::new(w, false)
            });
        match made {
            Ok(g) => {
                self.gfx = Some(g);
                self.last_frame = Instant::now();
            }
            Err(e) => {
                self.error = Some(e);
                el.exit();
            }
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::Resized(s) => {
                if let Some(g) = self.gfx.as_mut() {
                    g.resize([s.width, s.height]);
                }
            }
            WindowEvent::Focused(false) => self.keys.clear(),
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    let down = event.state == ElementState::Pressed;
                    if code == KeyCode::Escape && down {
                        el.exit();
                    } else {
                        self.keys.press(code, down);
                    }
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if self.gfx.is_some() {
            self.frame(el);
        }
    }
}

/// Opens a window and plays `session` until Escape or the window closes (or `exit_after_frames` frames, for checks).
pub fn play<G: Game>(session: Session<G>, exit_after_frames: Option<u32>) -> anyhow::Result<()> {
    let mut curr = DrawList::default();
    G::draw(session.state(), &mut curr);
    let mut prev = DrawList::default();
    G::draw(session.state(), &mut prev);
    let mut runner = GameRunner {
        session,
        clock: TickClock::new(G::TICK_RATE),
        tick_period: Duration::from_nanos(1_000_000_000 / u64::from(G::TICK_RATE.max(1))),
        gfx: None,
        keys: GameKeys::default(),
        stats: FrameStats::with_window(WINDOW),
        prev,
        curr,
        instances: Vec::new(),
        last_frame: Instant::now(),
        frames: 0,
        exit_after_frames,
        error: None,
    };
    let el = EventLoop::new()?;
    el.set_control_flow(ControlFlow::Poll);
    el.run_app(&mut runner)?;
    runner.error.map_or(Ok(()), Err)
}
