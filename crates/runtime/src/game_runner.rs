//! The windowed game runner: fixed ticks, interpolated drawing of the game's draw list, keyboard input.

use crate::bindings::{Action, ActionMap, BindingsError, InputSource, MouseButton};
use crate::clock::TickClock;
#[cfg(all(feature = "gamepad", not(target_arch = "wasm32")))]
use crate::gamepad::GamepadPoller;
use crate::gfx::Gfx;
use crate::input_state::InputState;
use crate::stats::{FrameStats, WINDOW};
#[cfg(feature = "audio")]
use audio::{AudioBackend, AudioPlayer, Bus};
#[cfg(feature = "audio")]
use game::Settings;
use game::session::Session;
use game::{DrawList, Game, Shell, View};
use render::draw_list::camera_for_view;
use render::frame::{Frame, build_frame};
use render::present::Camera;
use std::sync::Arc;
use std::time::Duration;
use web_time::Instant;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton as WinitMouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

/// Frames between title updates.
const TITLE_EVERY: u64 = 30;

/// Options configuring windowed gameplay in `play_with`.
pub struct PlayOptions {
    pub exit_after_frames: Option<u32>,
    pub bindings: ActionMap,
    #[cfg(feature = "audio")]
    pub audio: Option<AudioPlayer<Box<dyn AudioBackend>>>,
}

fn map_mouse_button(button: WinitMouseButton) -> Option<MouseButton> {
    match button {
        WinitMouseButton::Left => Some(MouseButton::Left),
        WinitMouseButton::Right => Some(MouseButton::Right),
        WinitMouseButton::Middle => Some(MouseButton::Middle),
        _ => None,
    }
}

/// Applies the shell's percentages to the corresponding audio buses.
#[cfg(feature = "audio")]
pub fn apply_shell_settings<B: AudioBackend>(audio: &mut AudioPlayer<B>, settings: Settings) {
    for (bus, percent) in [
        (Bus::Master, settings.master),
        (Bus::Music, settings.music),
        (Bus::Sfx, settings.effects),
    ] {
        audio.set_volume(bus, f32::from(percent.min(100)) / 100.0);
    }
}

/// Listener X coordinate in world units at the camera centre, shared by desktop, web, and tests.
pub fn listener_x(camera: &Camera) -> f32 {
    camera.center.chunk[0] as f32 * 1024.0 + camera.center.local[0].0 as f32 / 65536.0
}

/// Fills `out` with what a player draws for a game's `view` at `aspect`, `t` of the way from the `prev` tick's draw
/// list to `curr`'s in full daylight, and returns the camera.
pub fn build_view_frame(
    view: &View,
    prev: &DrawList,
    curr: &DrawList,
    t: f32,
    aspect: f32,
    out: &mut Frame,
) -> Camera {
    let camera = camera_for_view(view, aspect);
    build_frame(prev, curr, t, &camera, out);
    camera
}

/// Number of fixed simulation ticks to run this frame given the clock's due ticks and the game's
/// `tick_scale` (1 normally; greater than 1 for fast-forward such as sleep).
pub fn frame_tick_budget(due_ticks: u32, scale: u32) -> u32 {
    if due_ticks == 0 {
        0
    } else if scale <= 1 {
        due_ticks
    } else {
        due_ticks.saturating_mul(scale).min(scale)
    }
}

/// Builds a frame for the desktop or web player with the game's ambient light level.
pub fn build_view_frame_with_ambient(
    view: &View,
    prev: &DrawList,
    curr: &DrawList,
    t: f32,
    aspect: f32,
    ambient: u8,
    out: &mut Frame,
) -> Camera {
    let camera = build_view_frame(view, prev, curr, t, aspect, out);
    out.ambient = ambient;
    camera
}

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
    #[cfg(all(feature = "gamepad", not(target_arch = "wasm32")))]
    focused: bool,
    input: InputState,
    #[cfg(all(feature = "gamepad", not(target_arch = "wasm32")))]
    gamepads: GamepadPoller,
    #[cfg(feature = "audio")]
    audio: Option<AudioPlayer<Box<dyn AudioBackend>>>,
    stats: FrameStats,
    prev: DrawList,
    curr: DrawList,
    frame: Frame,
    last_frame: Instant,
    frames: u64,
    exit_after_frames: Option<u32>,
    escape_quits: bool,
    error: Option<anyhow::Error>,
}

impl<G: Game> GameRunner<G> {
    fn frame(&mut self, el: &ActiveEventLoop) {
        let now = Instant::now();
        let elapsed_ns =
            u64::try_from(now.duration_since(self.last_frame).as_nanos()).unwrap_or(u64::MAX);
        self.last_frame = now;
        #[cfg(all(feature = "gamepad", not(target_arch = "wasm32")))]
        self.gamepads.poll_if_focused(self.focused, &mut self.input);
        let (aspect, viewport) = self
            .gfx
            .as_ref()
            .map_or((16.0 / 9.0, [1280, 720]), |g| (g.aspect(), g.size));
        let (ticks, frac) = self.clock.advance(elapsed_ns);
        let scale = G::tick_scale(self.session.state()).max(1);
        for _ in 0..frame_tick_budget(ticks, scale) {
            let state = self.session.state();
            let camera = camera_for_view(&G::view(state), aspect);
            let inputs = self
                .input
                .take_tick_inputs_in(&camera, viewport, G::mouse_space(state));
            #[cfg(feature = "audio")]
            let settings = G::audio_settings(state);
            self.session.step(&inputs);
            #[cfg(feature = "audio")]
            if let Some(audio) = self.audio.as_mut() {
                if let Some(next) =
                    G::audio_settings(self.session.state()).filter(|next| Some(*next) != settings)
                {
                    apply_shell_settings(audio, next);
                }
                audio.handle_events_at(
                    self.session.events(),
                    self.session.event_positions(),
                    camera.center,
                    camera.half_extent_units[0],
                );
            }
            std::mem::swap(&mut self.prev, &mut self.curr);
            self.curr.clear();
            G::draw(self.session.state(), &mut self.curr);
            if scale > 1 && G::tick_scale(self.session.state()) <= 1 {
                break;
            }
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
        let state = self.session.state();
        let camera = build_view_frame_with_ambient(
            &G::view(state),
            &self.prev,
            &self.curr,
            t,
            g.aspect(),
            G::ambient(state),
            &mut self.frame,
        );
        g.clear = render::pipeline::clear_color(G::background(state));
        g.present_frame(&camera, &self.frame)
    }

    fn set_focused(&mut self, focused: bool) {
        #[cfg(all(feature = "gamepad", not(target_arch = "wasm32")))]
        {
            self.focused = focused;
            if !focused {
                self.gamepads.poll_if_focused(false, &mut self.input);
            }
        }
        if !focused {
            self.input.clear_focus();
            self.input.clear_all_pads();
        }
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
            WindowEvent::Focused(focused) => self.set_focused(focused),
            WindowEvent::CursorLeft { .. } => self.input.cursor_left(),
            WindowEvent::CursorMoved { position, .. } => {
                self.input
                    .set_cursor_px([position.x as f32, position.y as f32]);
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let down = state == ElementState::Pressed;
                #[cfg(feature = "audio")]
                if down && let Some(audio) = self.audio.as_mut() {
                    audio.unlock();
                }
                if let Some(btn) = map_mouse_button(button) {
                    self.input.set_mouse_button(btn, down);
                }
            }
            WindowEvent::MouseWheel { delta, .. } => match delta {
                MouseScrollDelta::LineDelta(_, y) => self.input.add_wheel_lines(y),
                MouseScrollDelta::PixelDelta(p) => self.input.add_wheel_pixels(p.y as f32),
            },
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    let down = event.state == ElementState::Pressed;
                    #[cfg(feature = "audio")]
                    if down && let Some(audio) = self.audio.as_mut() {
                        audio.unlock();
                    }
                    if code == KeyCode::Escape && down && self.escape_quits {
                        el.exit();
                    } else {
                        self.input.set_key(code, down);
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

/// Opens a window and plays `session` with custom bindings, optional audio, and frame limit.
pub fn play_with<G: Game>(session: Session<G>, opts: PlayOptions) -> anyhow::Result<()> {
    play_configured(session, opts, true).map(|_| ())
}

/// Adds Escape to player 1's Back action, preserving the configured keyboard and pad sources.
pub fn shell_bindings(mut map: ActionMap) -> Result<ActionMap, BindingsError> {
    let escape = InputSource::Key(KeyCode::Escape);
    let mut back = map.sources(0, Action::Back).to_vec();
    if !back.contains(&escape) {
        back.push(escape);
        map.rebind(0, Action::Back, back)?;
    }
    Ok(map)
}

/// Plays a shell and returns its final session for saving after the window closes.
pub fn play_shell<G: Game>(
    session: Session<Shell<G>>,
    mut opts: PlayOptions,
) -> anyhow::Result<Session<Shell<G>>> {
    opts.bindings = shell_bindings(opts.bindings)?;
    play_configured(session, opts, false)
}

fn play_configured<G: Game>(
    session: Session<G>,
    opts: PlayOptions,
    escape_quits: bool,
) -> anyhow::Result<Session<G>> {
    let mut curr = DrawList::default();
    G::draw(session.state(), &mut curr);
    let mut prev = DrawList::default();
    G::draw(session.state(), &mut prev);
    #[cfg(feature = "audio")]
    let audio = opts.audio.map(|mut audio| {
        if let Some(settings) = G::audio_settings(session.state()) {
            apply_shell_settings(&mut audio, settings);
        }
        audio
    });
    let mut runner = GameRunner {
        session,
        clock: TickClock::new(G::TICK_RATE),
        tick_period: Duration::from_nanos(1_000_000_000 / u64::from(G::TICK_RATE.max(1))),
        gfx: None,
        #[cfg(all(feature = "gamepad", not(target_arch = "wasm32")))]
        focused: true,
        input: InputState::new(opts.bindings),
        #[cfg(all(feature = "gamepad", not(target_arch = "wasm32")))]
        gamepads: GamepadPoller::try_new(),
        #[cfg(feature = "audio")]
        audio,
        stats: FrameStats::with_window(WINDOW),
        prev,
        curr,
        frame: Frame::default(),
        last_frame: Instant::now(),
        frames: 0,
        exit_after_frames: opts.exit_after_frames,
        escape_quits,
        error: None,
    };
    let el = EventLoop::new()?;
    el.set_control_flow(ControlFlow::Poll);
    el.run_app(&mut runner)?;
    runner.error.map_or(Ok(runner.session), Err)
}

/// Opens a window and plays `session` until Escape or the window closes (or `exit_after_frames` frames, for checks).
pub fn play<G: Game>(session: Session<G>, exit_after_frames: Option<u32>) -> anyhow::Result<()> {
    play_with(
        session,
        PlayOptions {
            exit_after_frames,
            bindings: ActionMap::default(),
            #[cfg(feature = "audio")]
            audio: None,
        },
    )
}
