//! The winit web event loop for one game: draws the game's draw list into the canvas.

use crate::gfx::init_gfx;
use audio::{AudioBackend, AudioPlayer};
use game::session::Session;
use game::{DrawList, Game};
use render::draw_list::camera_for_view;
use render::frame::Frame;
use runtime::bindings::{ActionMap, MouseButton};
use runtime::clock::TickClock;
use runtime::config::{Common, session_at};
use runtime::game_runner::{
    apply_shell_settings, build_view_frame_with_ambient, frame_tick_budget, shell_bindings,
};
use runtime::gfx::Gfx;
use runtime::input_state::InputState;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_time::Instant;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton as WinitMouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::PhysicalKey;
use winit::platform::web::{EventLoopExtWebSys, WindowAttributesExtWebSys};
use winit::window::{Window, WindowId};

/// What `status` reports; the browser is single threaded, so a thread-local is shared with the event loop safely.
#[derive(Default)]
struct Status {
    tick: u32,
    hash: String,
    checkpoint: Option<String>,
    ended: Option<crate::Ended>,
    sleeping: bool,
}

thread_local! {
    static STATUS: RefCell<Status> = RefCell::new(Status::default());
    static BINDINGS: RefCell<(u64, ActionMap)> = RefCell::new((0, ActionMap::default()));
}

pub fn set_bindings(map: ActionMap) {
    BINDINGS.with(|b| {
        let mut slot = b.borrow_mut();
        slot.0 = slot.0.wrapping_add(1);
        slot.1 = map;
    });
}

fn map_mouse_button(button: WinitMouseButton) -> Option<MouseButton> {
    match button {
        WinitMouseButton::Left => Some(MouseButton::Left),
        WinitMouseButton::Right => Some(MouseButton::Right),
        WinitMouseButton::Middle => Some(MouseButton::Middle),
        _ => None,
    }
}

pub fn status() -> String {
    STATUS.with(|s| {
        let s = s.borrow();
        crate::status_json_with_sleep(
            s.tick,
            &s.hash,
            s.checkpoint.as_deref(),
            s.ended,
            s.sleeping,
        )
    })
}

/// Shows the fallback message when the page has an element with this id.
const FALLBACK_ID: &str = "fallback";

fn show_fallback(message: &str) {
    web_sys::console::error_1(&message.into());
    let element = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id(FALLBACK_ID));
    if let Some(e) = element {
        e.set_text_content(Some(message));
        let _ = e.remove_attribute("hidden");
    }
}

/// Direct DOM `pointerdown`/`keydown` listeners on the canvas that synchronously call `AudioContext::resume()`.
struct GestureUnlockGuard {
    target: web_sys::EventTarget,
    closure: Closure<dyn FnMut(web_sys::Event)>,
}

impl GestureUnlockGuard {
    fn attach(canvas: &web_sys::HtmlCanvasElement, ctx: web_sys::AudioContext) -> Option<Self> {
        let target: web_sys::EventTarget = canvas.clone().into();
        let closure = Closure::<dyn FnMut(web_sys::Event)>::new(move |_ev: web_sys::Event| {
            if ctx.state() == web_sys::AudioContextState::Suspended {
                let _ = ctx.resume();
            }
        });
        for &event_name in crate::AUDIO_UNLOCK_EVENTS {
            if target
                .add_event_listener_with_callback(event_name, closure.as_ref().unchecked_ref())
                .is_err()
            {
                for &attached in crate::AUDIO_UNLOCK_EVENTS {
                    let _ = target.remove_event_listener_with_callback(
                        attached,
                        closure.as_ref().unchecked_ref(),
                    );
                }
                return None;
            }
        }
        Some(Self { target, closure })
    }
}

impl Drop for GestureUnlockGuard {
    fn drop(&mut self) {
        for &event_name in crate::AUDIO_UNLOCK_EVENTS {
            let _ = self.target.remove_event_listener_with_callback(
                event_name,
                self.closure.as_ref().unchecked_ref(),
            );
        }
    }
}

struct Player<G: Game> {
    canvas: web_sys::HtmlCanvasElement,
    session: Session<G>,
    gfx: Rc<RefCell<Option<Gfx>>>,
    started: bool,
    /// See `crate::attended`.
    attended: bool,
    focused: bool,
    clock: TickClock,
    input: InputState,
    use_shell_bindings: bool,
    bindings_rev: u64,
    audio: Option<AudioPlayer<Box<dyn AudioBackend>>>,
    _audio_unlock: Option<GestureUnlockGuard>,
    ends: crate::EndWatch,
    /// The tick whose hash `status` keeps as the checkpoint.
    checkpoint: u32,
    last_frame: Instant,
    prev: DrawList,
    curr: DrawList,
    frame: Frame,
}

impl<G: Game> Player<G> {
    /// Runs the ticks that are due, draws one interpolated frame, and asks for the next animation frame.
    fn frame(&mut self) {
        BINDINGS.with(|b| {
            let slot = b.borrow();
            if slot.0 != self.bindings_rev {
                let map = if self.use_shell_bindings {
                    shell_bindings(slot.1.clone()).unwrap_or_else(|_| slot.1.clone())
                } else {
                    slot.1.clone()
                };
                self.input.set_map(map);
                self.bindings_rev = slot.0;
            }
        });
        let now = Instant::now();
        let elapsed = now.duration_since(self.last_frame);
        self.last_frame = now;
        let ns = if crate::runs(self.attended, self.focused) {
            u64::try_from(elapsed.as_nanos()).unwrap_or(u64::MAX)
        } else {
            0
        };
        let (aspect, viewport) = self
            .gfx
            .borrow()
            .as_ref()
            .map_or((16.0 / 9.0, [1280, 720]), |g| (g.aspect(), g.size));
        let (ticks, frac) = self
            .clock
            .advance(ns.min(Duration::from_secs(1).as_nanos() as u64));
        let scale = G::tick_scale(self.session.state()).max(1);
        let mut ran = 0u32;
        for _ in 0..frame_tick_budget(ticks, scale) {
            let state = self.session.state();
            let camera = camera_for_view(&G::view(state), aspect);
            let inputs = self
                .input
                .take_tick_inputs_in(&camera, viewport, G::mouse_space(state));
            let settings = G::audio_settings(state);
            self.session.step(&inputs);
            ran += 1;
            let tick = self.session.tick_index();
            self.ends.after_step(&inputs, self.session.events(), tick);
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
            if self.session.tick_index() == self.checkpoint {
                let hash = self.session.hash().to_hex();
                STATUS.with(|s| s.borrow_mut().checkpoint = Some(hash));
            }
            if scale > 1 && G::tick_scale(self.session.state()) <= 1 {
                break;
            }
        }
        if ran > 0 {
            let (tick, hash) = (self.session.tick_index(), self.session.hash().to_hex());
            let sleeping = G::tick_scale(self.session.state()) > 1;
            STATUS.with(|s| {
                let mut s = s.borrow_mut();
                s.tick = tick;
                s.hash = hash;
                s.ended = self.ends.ended();
                s.sleeping = sleeping;
            });
        }
        let mut slot = self.gfx.borrow_mut();
        let Some(g) = slot.as_mut() else { return };
        if !g.is_hidden() {
            let state = self.session.state();
            let camera = build_view_frame_with_ambient(
                &G::view(state),
                &self.prev,
                &self.curr,
                frac,
                g.aspect(),
                G::ambient(state),
                &mut self.frame,
            );
            g.clear = render::pipeline::clear_color(G::background(state));
            if let Err(e) = g.present_frame(&camera, &self.frame) {
                show_fallback(&format!("drawing failed: {e:#}"));
            }
        }
        g.window.request_redraw();
    }
}

impl<G: Game> ApplicationHandler for Player<G> {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.started {
            return;
        }
        self.started = true;
        let attrs = Window::default_attributes()
            .with_canvas(Some(self.canvas.clone()))
            .with_prevent_default(true)
            .with_active(!self.attended);
        let window = match el.create_window(attrs) {
            Ok(w) => Arc::new(w),
            Err(e) => return show_fallback(&format!("could not create the window: {e}")),
        };
        let slot = self.gfx.clone();
        // A player focuses the canvas by clicking it, which starts the game; a bot match takes focus at once. (An
        // active window would focus the canvas as it is created, so only a bot match's is active.)
        let take_focus = !self.attended;
        wasm_bindgen_futures::spawn_local(async move {
            match init_gfx(window.clone()).await {
                Ok(g) => {
                    *slot.borrow_mut() = Some(g);
                    if take_focus {
                        window.focus_window();
                    }
                    window.request_redraw();
                }
                Err(e) => show_fallback(&format!("{e:#}")),
            }
        });
    }

    fn window_event(&mut self, _el: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::Resized(s) => {
                if let Some(g) = self.gfx.borrow_mut().as_mut() {
                    g.resize([s.width, s.height]);
                }
            }
            WindowEvent::RedrawRequested => self.frame(),
            WindowEvent::Focused(focused) => {
                self.focused = focused;
                if !focused {
                    self.input.clear_focus();
                    self.input.clear_all_pads();
                }
            }
            WindowEvent::CursorLeft { .. } => self.input.cursor_left(),
            WindowEvent::CursorMoved { position, .. } => {
                self.input
                    .set_cursor_px([position.x as f32, position.y as f32]);
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let down = state == ElementState::Pressed;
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
                    if down && let Some(audio) = self.audio.as_mut() {
                        audio.unlock();
                    }
                    self.input.set_key(code, down);
                }
            }
            _ => {}
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn run<G: Game + 'static>(
    canvas: web_sys::HtmlCanvasElement,
    checkpoint: u32,
    default_config: &str,
    seed: u32,
    sets: Vec<String>,
    audio: Option<AudioPlayer<Box<dyn AudioBackend>>>,
    audio_unlock: Option<GestureUnlockGuard>,
    use_shell_bindings: bool,
) -> anyhow::Result<()> {
    let attended = crate::attended(&sets);
    let common = Common {
        seed,
        sets,
        ..Common::default()
    };
    let session = session_at::<G>(default_config, &common, 0)?;
    let (mut prev, mut curr) = (DrawList::default(), DrawList::default());
    G::draw(session.state(), &mut prev);
    G::draw(session.state(), &mut curr);
    STATUS.with(|s| {
        *s.borrow_mut() = Status {
            tick: 0,
            hash: session.hash().to_hex(),
            checkpoint: None,
            ended: None,
            sleeping: G::tick_scale(session.state()) > 1,
        }
    });
    let (bindings_rev, map) = BINDINGS.with(|b| b.borrow().clone());
    let map = if use_shell_bindings {
        shell_bindings(map)?
    } else {
        map
    };
    let audio = audio.map(|mut audio| {
        if let Some(settings) = G::audio_settings(session.state()) {
            apply_shell_settings(&mut audio, settings);
        }
        audio
    });
    let player = Player {
        canvas,
        session,
        gfx: Rc::new(RefCell::new(None)),
        started: false,
        attended,
        focused: false,
        clock: TickClock::new(G::TICK_RATE),
        input: InputState::new(map),
        use_shell_bindings,
        bindings_rev,
        audio,
        _audio_unlock: audio_unlock,
        ends: crate::EndWatch::default(),
        checkpoint,
        last_frame: Instant::now(),
        prev,
        curr,
        frame: Frame::default(),
    };
    let el = EventLoop::new()?;
    el.set_control_flow(ControlFlow::Wait);
    el.spawn_app(player);
    Ok(())
}

pub fn start(canvas_id: &str, game: &str, seed: u32, sets: Vec<String>) -> anyhow::Result<()> {
    let canvas = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id(canvas_id))
        .and_then(|e| e.dyn_into::<web_sys::HtmlCanvasElement>().ok())
        .ok_or_else(|| anyhow::anyhow!("no canvas with id {canvas_id:?}"))?;
    let at = crate::checkpoint_tick(game);
    match game {
        "pong" => {
            let (backend, unlock_guard) = match audio::WebBackend::try_new() {
                Ok(web_backend) => {
                    let guard = GestureUnlockGuard::attach(&canvas, web_backend.context().clone());
                    (Box::new(web_backend) as Box<dyn AudioBackend>, guard)
                }
                Err(err) => (audio::backend_or_silent(Err(err)), None),
            };
            let audio = pong::sounds::audio_player(backend).ok();
            run::<pong::Pong>(
                canvas,
                at,
                include_str!("../../pong/pong.json"),
                seed,
                sets,
                audio,
                unlock_guard,
                false,
            )
        }
        "lantern" => {
            let default = include_str!("../../lantern/lantern.json");
            run::<lantern::Lantern>(canvas, at, default, seed, sets, None, None, false)
        }
        "survival" => {
            let default = include_str!("../../survival/survival.json");
            run::<game::Shell<survival::SurvivalRun>>(
                canvas, at, default, seed, sets, None, None, true,
            )
        }
        other => anyhow::bail!(
            "unknown game {other:?}; valid games: {}",
            crate::GAMES.join(", ")
        ),
    }
}
