//! The windowed game runner: fixed ticks, interpolated drawing of the game's draw list, keyboard input.

use crate::bindings::{Action, ActionMap, BindingsError, InputSource};
use crate::clock::TickClock;
use crate::console::DevConsole;
#[cfg(not(target_arch = "wasm32"))]
use crate::console::{ConsoleTarget, DevKeyEvent, route_dev_key};
use crate::frame_cost::CostMeter;
use crate::game_saves::{QuickKey, SaveAction, SaveHook, SaveWriter, save_actions, toast_lines};
use crate::gfx::Gfx;
#[cfg(not(target_arch = "wasm32"))]
use crate::input::TextReport;
#[cfg(not(target_arch = "wasm32"))]
use crate::input::desktop::{SharedDesktop, WindowInput, window_input};
use crate::input::{
    self, MotionSampler, MouseTilt, RunnerInput, TouchDesk, TouchFile, TouchPhase, TouchPointer,
    TouchStore,
};
use crate::launch::{DeviceClock, LaunchDriver, LiveSession, SlotProfile};
use crate::overlay::{DebugOverlay, OverlayMeter, copy_frame};
use crate::plans::Plans;
use crate::profiler::{MonotonicClock, Profiler};
use crate::progress::ProgressKeeper;
use crate::stats::{FrameStats, WINDOW};
use crate::toast::Toasts;
use crate::window::{WindowChange, WindowPlace};
#[cfg(feature = "audio")]
use audio::{AudioBackend, AudioPlayer, Bus};
#[cfg(feature = "audio")]
use game::Settings;
use game::platform::{InputKind, Platform, SafeView, TouchMode};
use game::profile::ScopeRecorder;
use game::progress::{DrawCtx, NoRecord, Record};
use game::session::Session;
use game::touch_controls::ADJUST_TOUCH;
use game::{DrawList, EscapeKey, Game, Inputs, Shell, View};
use render::draw_list::camera_for_view;
use render::frame::{Frame, build_frame};
use render::plan::listener_camera_in;
use render::plan::pointer_camera_in;
use render::present::Camera;
use std::sync::Arc;
use std::time::Duration;
use web_time::Instant;
use winit::application::ApplicationHandler;
#[cfg(not(any(target_os = "ios", target_os = "android")))]
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::KeyCode;
use winit::window::{Window, WindowId};

#[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
mod tools;

mod limits;
mod speed;

/// Why the live session refused a loaded save, in the player's words: the reason alone, without an error kind.
fn refusal(e: game::session::SessionError) -> String {
    match e {
        game::session::SessionError::Config(why) => why,
        e => e.to_string(),
    }
}

/// Nanoseconds since `start`.
fn nanos_since(start: Instant) -> u64 {
    u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX)
}

/// Frames between title updates.
const TITLE_EVERY: u64 = 30;

/// Options configuring windowed gameplay in `play_with`.
pub struct PlayOptions {
    pub exit_after_frames: Option<u32>,
    pub bindings: ActionMap,
    /// Recorded inputs to play back in place of the keyboard, mouse and gamepad.
    pub replay: Option<ReplayInputs>,
    /// Reload the config file when it changes, restarting the session on the new config.
    pub watch_config: Option<crate::config::ConfigWatch>,
    /// Reload the game's shaders from a folder when their files change (not on the web, iOS or Android). While a
    /// watch is set, a material that fails draws as the engine's magenta error material instead of plainly.
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
    pub shader_watch: Option<crate::shader_watch::ShaderWatch>,
    /// Swap in the game's atlas pages and sounds when their files change (QW2-3), as `linterna::Play::asset_dir`
    /// sets up in development builds (not on the web, iOS or Android).
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
    pub asset_watch: Option<crate::asset_watch::AssetWatch>,
    /// The folder of the game's on-demand tools and their mailbox, used in desktop debug builds and desktop
    /// release builds with the `tuning-tools` feature.
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
    pub tools: Option<std::path::PathBuf>,
    /// The quality tier the window draws at, or `None` for the device's default (render contract, Fixed rule 16).
    pub quality: Option<game::render::Quality>,
    /// Where F9 saves a bug report (replay, state and screenshot); `None` turns the key off.
    pub bug_reports: Option<std::path::PathBuf>,
    /// Starts the debug overlay shown; F3 shows and hides it unless the game sets `Game::DEBUG_OVERLAY_KEY` to false.
    pub debug_overlay: bool,
    /// Shows captions for the sounds the audio config captions (QW-4). Needs `audio` and an audio player.
    pub captions: bool,
    /// Enables the native screen-reader bridge (default `true`; stays lazy until AT attaches).
    pub screen_reader: bool,
    /// Host-side announcement specs overriding or extending `G::announcements()`.
    pub announcements: Vec<ui::a11y::AnnouncementSpec>,
    /// The save slots that keep the game's achievements and high scores (Q-8); `None` keeps nothing. A replay
    /// never writes them.
    pub progress: Option<crate::saves::SaveSlots>,
    #[cfg(feature = "audio")]
    pub audio: Option<AudioPlayer<Box<dyn AudioBackend>>>,
    /// The game's UI host (theme, strings and controls); `None` draws widgets with the default theme.
    pub ui: Option<ui::Host>,
    /// For a game with `Game::LAUNCH_CONTEXT`: its profile, seeds and capabilities across sessions (E4). The window
    /// then plays launched sessions on the given session's config, ending and restarting them as the game and the
    /// device say. Ignored for other games and when playing a replay.
    pub launch: Option<LaunchDriver<SlotProfile, DeviceClock>>,
    /// The host services the game asks with `TickCtx::ask`, such as its store (HS). A replay asks nobody.
    pub services: Option<services::ServiceHost>,
    /// A folder of the game's clips, searched before the default ones.
    pub videos: Option<std::path::PathBuf>,
    /// Measures a game that goes through sections by itself (`TickCtx::speed_section`), with the numbers on the screen.
    pub speed_test: Option<crate::speed_test::SpeedTest>,
}

/// A recording's inputs, one per tick, played back `speed` times faster than real time (F-86).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReplayInputs {
    pub inputs: Vec<Inputs>,
    pub speed: u32,
}

impl ReplayInputs {
    /// The recorded input for `tick`, or `None` once the recording has ended (playback then holds there).
    pub fn at(&self, tick: u32) -> Option<Inputs> {
        self.inputs.get(tick as usize).copied()
    }

    /// Ticks to run for `due` real-time ticks: `speed` (at least one) times as many.
    pub fn ticks_for(&self, due: u32) -> u32 {
        due.saturating_mul(self.speed.max(1))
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

/// [`frame_tick_budget`] on a phone, which draws `hz` frames a second of a game that ticks `tick_rate` times. Fewer
/// frames have more ticks each, so fast-forward goes as fast at 30 frames a second as at 60 or 120. A frame that
/// stalled still catches up on no more than one frame's worth.
pub fn frame_tick_budget_at(due_ticks: u32, scale: u32, tick_rate: u32, hz: u32) -> u32 {
    if scale <= 1 {
        return due_ticks;
    }
    let each_frame = tick_rate.div_ceil(hz.max(1)).max(1);
    due_ticks.min(each_frame).saturating_mul(scale)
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
    /// The session, stepped and replaced only through `LiveSession` (E4 rule 17).
    live: LiveSession<G, SlotProfile, DeviceClock>,
    /// When the app left the foreground (suspended, or the window lost focus), for E4's restart after a long
    /// background.
    background_since: Option<Instant>,
    clock: TickClock,
    /// Time between ticks, used to sleep until the next one while the window is minimized.
    tick_period: Duration,
    gfx: Option<Gfx>,
    #[cfg(not(target_arch = "wasm32"))]
    desktop: SharedDesktop,
    input: RunnerInput,
    /// On-screen controls, shown on iOS from the start and elsewhere after the first touch (F-141).
    touch: TouchDesk,
    /// The first finger as the pointer, for games whose `Game::TOUCH` makes a finger the pointer (M-31).
    pointer: TouchPointer,
    /// What the fingers on widgets did since the last frame, in the modes with touch controls.
    widget_touches: Vec<input::DeviceEvent>,
    /// How the phone is held and moved, for games with `Game::MOTION`.
    motion: MotionSampler,
    #[cfg(target_os = "ios")]
    apple_motion: input::AppleMotion,
    /// The sensors' events, once the activity listens to them.
    #[cfg(target_os = "android")]
    android_motion: Option<input::AndroidMotion>,
    /// Where the player looks, for games with `Game::FACE`.
    face: input::FaceSampler,
    #[cfg(target_os = "ios")]
    apple_face: input::AppleFace,
    /// The motion sensors' desktop stand-in, in development builds.
    mouse_tilt: Option<MouseTilt>,
    /// The desktop stand-in for a crank, for games with `Game::CRANK`.
    crank: Option<input::CrankKeys>,
    /// The current draw list with the touch controls or the debug overlay added, rebuilt each frame they are shown.
    overlay: DrawList,
    /// Whether the debug overlay is shown, and its key.
    debug: DebugOverlay,
    /// Frame and tick times for the debug overlay.
    meter: OverlayMeter,
    /// Per-system profiler over recent ticks and reusable out-of-band scope recorder.
    profiler: Profiler,
    recorder: ScopeRecorder,
    /// Runner-side developer console toggled with Backquote.
    console: DevConsole,
    /// Set whenever the console opens so held game controls are cleared on the next frame.
    console_opened: bool,
    /// Sound captions, when they are on and there is an audio player.
    #[cfg(feature = "audio")]
    captions: Option<audio::captions::Captions>,
    /// Audio-free caption buffer used when `audio` is off or absent and captions are enabled.
    caption_buf: crate::captions::CaptionBuffer,
    captions_on: bool,
    /// Screen-reader and caption announcement tracker, decoupled from audio hardware.
    announcer: ui::a11y::Announcer,
    /// Event kinds whose winning announcement rule came from `AudioConfig`.
    audio_owned: std::collections::BTreeSet<String>,
    #[cfg(all(feature = "screen-reader", not(target_arch = "wasm32")))]
    pending_a11y: Vec<accesskit::ActionRequest>,
    /// The game's achievements and high scores, recorded after each live tick.
    progress: Option<ProgressKeeper<crate::saves::SaveSlots>>,
    /// Toasts for achievements unlocked while playing.
    toasts: Toasts,
    /// The app is in the background (iOS): no ticks and no drawing until it resumes.
    suspended: bool,
    /// The device as games see it in `draw_on` (F-159).
    platform: Platform,
    /// The screen's covered edges as fractions (left, top, right, bottom), for the world camera.
    safe: [f32; 4],
    /// The window's insets in drawable pixels (top, bottom, left, right); zero off iOS.
    insets: [u32; 4],
    /// The window as the game's screen was last placed in it.
    place: WindowPlace,
    /// The picture of a game with `Game::ONE_BIT`, drawn in place of its draw list.
    one_bit: Option<crate::one_bit::Display>,
    /// The next tick carries `buttons::RESUMED`: the app just came back from the background.
    resume_pending: bool,
    #[cfg(all(any(target_os = "ios", target_os = "android"), feature = "audio"))]
    audio_policy: audio::SessionPolicy,
    /// A hardware keyboard's held keys, polled each frame (iOS).
    #[cfg(target_os = "ios")]
    keyboard: crate::input::HidKeys,
    /// Set when a polled pad's button goes down, to hide the touch controls (iOS and Android).
    pads_used: Option<std::rc::Rc<std::cell::Cell<bool>>>,
    #[cfg(feature = "audio")]
    audio: Option<AudioPlayer<Box<dyn AudioBackend>>>,
    /// The clips of a game that has any.
    video: Option<crate::video::VideoHost>,
    /// `PlayOptions.videos`, for bug report screenshots.
    #[cfg(not(target_arch = "wasm32"))]
    videos_dir: Option<std::path::PathBuf>,
    stats: FrameStats,
    prev: DrawList,
    curr: DrawList,
    prev_3d: game::d3::DrawList3d,
    curr_3d: game::d3::DrawList3d,
    window_focused: bool,
    cursor_locked: bool,
    plans: Plans,
    last_frame: Instant,
    frames: u64,
    exit_after_frames: Option<u32>,
    escape_quits: bool,
    replay: Option<ReplayInputs>,
    /// F6 rewind and branch, in debug builds or with the `rewind` feature.
    rewind: Option<crate::rewind::Rewind<G>>,
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
    tools: Option<tools::Tools<G>>,
    watch_config: Option<crate::config::ConfigWatch>,
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
    shader_watch: Option<crate::shader_watch::ShaderWatch>,
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
    asset_watch: Option<crate::asset_watch::AssetWatch>,
    quality: Option<game::render::Quality>,
    /// Where F9 saves a bug report; the web player has no file system to save one to.
    #[cfg(not(target_arch = "wasm32"))]
    bug_reports: Option<std::path::PathBuf>,
    /// The game's widgets: resolved each due tick, drawn each frame (UI contract, Fixed rules 10 and 17).
    ui: crate::runner_ui::RunnerUi,
    /// The game's progress saves (a `SaveGame` played with `linterna::play(..).saves()`), or `None`.
    saves: Option<RunnerSaves<G>>,
    #[cfg_attr(
        not(all(feature = "screen-reader", not(target_arch = "wasm32"))),
        allow(dead_code)
    )]
    a11y: crate::a11y::Bridge,
    #[cfg(all(feature = "screen-reader", not(target_arch = "wasm32")))]
    a11y_proxy: Option<winit::event_loop::EventLoopProxy<RunnerEvent>>,
    speed: Option<speed::Speed>,
    /// What frames cost, for a game that asks ([`Game::FRAME_COST`]).
    cost: Option<CostMeter>,
    limits: limits::Limits,
    error: Option<anyhow::Error>,
}

/// Custom event-loop messages delivered to `GameRunner`.
enum RunnerEvent {
    #[cfg(all(feature = "screen-reader", not(target_arch = "wasm32")))]
    AccessKit(accesskit_winit::Event),
}

#[cfg(all(feature = "screen-reader", not(target_arch = "wasm32")))]
impl From<accesskit_winit::Event> for RunnerEvent {
    fn from(event: accesskit_winit::Event) -> Self {
        RunnerEvent::AccessKit(event)
    }
}

/// The window's save slots: the game's hook, the writer thread, and a quick-save key waiting for the frame.
struct RunnerSaves<G: Game> {
    hook: Box<dyn SaveHook<G>>,
    writer: SaveWriter,
    quick: Option<QuickKey>,
    /// The quick-save keys are on: the game allows them and binds neither key itself. Not read on wasm, where the
    /// `web` crate's player handles the keys (`web::saves::PageSaves`).
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    quick_allowed: bool,
}

/// Snapshots a session loaded from a save keeps: one a second, as `linterna play` does.
fn load_snapshot_every<G: Game>() -> u32 {
    G::TICK_RATE.max(1)
}

impl<G: Game> GameRunner<G> {
    fn frame(&mut self, el: &ActiveEventLoop) {
        let now = Instant::now();
        let elapsed_ns =
            u64::try_from(now.duration_since(self.last_frame).as_nanos()).unwrap_or(u64::MAX);
        self.last_frame = now;
        // iOS and Android change the insets, and iOS the fold, with no event or some frames after one.
        self.follow_window();
        let viewport = self.viewport();
        self.sync_cursor_grab();
        if self
            .pads_used
            .as_ref()
            .is_some_and(|used| used.replace(false))
        {
            self.touch.hide();
        }
        self.touch.advance(elapsed_ns);
        for problem in self.touch.take_problems() {
            eprintln!("touch controls: {problem}");
        }
        let adjusting = self.touch.holds_off();
        let suppress_controls = self.console.is_open() || self.console_opened || adjusting;
        let mut touched = Vec::new();
        #[cfg(target_os = "ios")]
        {
            let mut held = Vec::new();
            ios_native::keyboard::held(&crate::input::HID_KEYS, &mut held);
            self.keyboard.update(&held, &mut touched);
            if touched.contains(&input::DeviceEvent::Key(input::KeyCode::Escape, true)) {
                self.touch.finish();
            }
        }
        // Keys from a hardware keyboard on iOS come first; the touch controls' keys mean the player touched.
        if !suppress_controls
            && let Some(kind) = touched.iter().rev().find_map(crate::platform::input_kind)
        {
            self.platform.last_input = kind;
        }
        if suppress_controls {
            self.touch.release_all();
            self.pointer.release_all();
            self.widget_touches.clear();
            self.touch.drain(&mut touched);
            // Drain any split release tail queued by TouchPointer without forwarding to game input.
            let mut discarded = Vec::new();
            loop {
                let len = discarded.len();
                self.pointer.drain(&mut discarded);
                if discarded.len() == len {
                    break;
                }
            }
        } else {
            let before = touched.len();
            self.touch.drain(&mut touched);
            self.pointer.drain(&mut touched);
            touched.append(&mut self.widget_touches);
            if touched.len() > before {
                self.platform.last_input = InputKind::Touch;
            }
            for event in touched {
                self.input.push_device(event);
            }
        }
        #[cfg(all(target_os = "ios", feature = "audio"))]
        self.audio_session(None);
        #[cfg(all(target_os = "android", feature = "audio"))]
        self.android_audio_session(None);
        #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
        let hold = self.begin_input(el, viewport);
        #[cfg(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))]
        let hold = {
            self.input.begin_frame();
            false
        };
        // Nothing ticks while the player adjusts the touch controls.
        let hold = hold || adjusting;
        let scrubbing = self.rewind.as_ref().is_some_and(|r| r.is_scrubbing());
        let clear_inputs = crate::console::take_clear_held(&self.console, &mut self.console_opened)
            || scrubbing
            || adjusting;
        if clear_inputs {
            self.input.clear_controls();
        }
        self.read_motion(elapsed_ns, clear_inputs || hold);
        self.ui.ingest(self.input.frame_events(), viewport);
        if clear_inputs {
            self.pointer.drop_fingers();
            self.ui.clear_pointer();
        }
        // The UI reads text from the frame's events; what the shared state keeps for a captured field is not needed.
        self.input.take_text(&mut Vec::new());
        if !clear_inputs {
            let used = self
                .input
                .adapter_events()
                .iter()
                .rev()
                .find_map(|e| match e {
                    input::HostEvent::Device(d) => crate::platform::input_kind(d),
                    _ => None,
                });
            if let Some(kind) = used {
                self.platform.last_input = kind;
            }
        }
        #[cfg(feature = "audio")]
        if let Some(captions) = self.captions.as_mut() {
            captions.advance(elapsed_ns);
        }
        self.caption_buf.advance(elapsed_ns);
        let ms = u32::try_from(elapsed_ns / 1_000_000).unwrap_or(u32::MAX);
        self.announcer.advance(ms);
        self.drain_a11y_actions(scrubbing);
        let (ticks, frac) = self.clock.advance(elapsed_ns);
        let scale = G::tick_scale(self.live.session().state()).max(1);
        let due = self.replay.as_ref().map_or(ticks, |r| r.ticks_for(ticks));
        let due = self.rewind.as_ref().map_or(due, |r| r.frame_ticks(due));
        // A held game shows its last tick, not somewhere on the way to it.
        let (due, frac) = if hold { (0, 1.0) } else { (due, frac) };
        if self.touch.take_changed() {
            self.redraw_in_place();
        }
        let budget = match self.limits.hz() {
            Some(hz) => frame_tick_budget_at(due, scale, G::TICK_RATE, hz),
            None => frame_tick_budget(due, scale),
        };
        for _ in 0..budget {
            self.begin_tick();
            self.sync_cursor_grab();
            let state = self.live.session().state();
            let (plan, view) = (&self.plans.curr, G::view(state));
            let camera = pointer_camera_in(plan, &view, viewport, self.safe);
            let listener = listener_camera_in(plan, &view, viewport, self.safe);
            let listener_3d = self
                .curr_3d
                .cameras()
                .last()
                .map(|c| (c.eye, c.orientation));
            let mut live = self.input.take_tick_inputs(&camera, G::mouse_space(state));
            if std::mem::take(&mut self.resume_pending) {
                live.players[0].buttons |= game::buttons::RESUMED;
            }
            live.motion = self.motion.take();
            live.face = self.face.take();
            live.crank = self.crank.as_mut().map(input::CrankKeys::take);
            let cues = self.ui.tick_live(&mut self.live, &mut live);
            live.fingers = self.ui.fingers(&mut self.pointer);
            #[cfg(feature = "audio")]
            if let Some(audio) = self.audio.as_mut() {
                let started = Instant::now();
                let mut sink = crate::ui_feed::AudioCues(audio);
                ui::play_cues(self.ui.host().theme(), &cues, &mut sink);
                self.meter.audio(nanos_since(started));
            }
            let _ = cues;
            let inputs = match &self.replay {
                Some(replay) => match replay.at(self.live.session().tick_index()) {
                    Some(recorded) => recorded,
                    None => break,
                },
                None => live,
            };
            #[cfg(feature = "audio")]
            let settings = G::audio_settings(self.live.session().state());
            self.recorder.reset();
            let started = Instant::now();
            let tick_tok = self.recorder.enter("tick");
            self.live.step_profiled(&inputs, &mut self.recorder);
            if let Some(rewind) = self.rewind.as_mut() {
                rewind.after_step();
            }
            self.recorder.exit(tick_tok);
            let tick_ns = nanos_since(started);
            self.meter.tick(tick_ns);
            self.print_launch_warnings();
            self.speed_events();
            if self.replay.is_none() {
                self.send_haptics();
                let events = self.live.session().events();
                if events.iter().any(|e| e.kind == ADJUST_TOUCH) {
                    self.touch.request();
                }
            }
            if let Some(keeper) = self.progress.as_mut() {
                if let Err(e) = keeper.after_tick(self.live.session().events()) {
                    eprintln!("achievements and scores not saved: {e}");
                }
                self.toasts.push_unlocked::<G>(keeper.take_unlocked());
            }
            self.step_video();
            #[cfg(feature = "audio")]
            if let Some(audio) = self.audio.as_mut() {
                let started = Instant::now();
                if let Some(next) = G::audio_settings(self.live.session().state())
                    .filter(|next| Some(*next) != settings)
                {
                    apply_shell_settings(audio, next);
                }
                audio.handle_events_at_3d(
                    self.live.session().events(),
                    self.live.session().event_positions(),
                    self.live.session().event_positions_3d(),
                    listener.center,
                    listener.half_extent_units[0],
                    listener_3d,
                );
                if let Some(captions) = self.captions.as_mut() {
                    let strings = self.ui.strings();
                    captions.hear_3d_with(
                        self.live.session().events(),
                        self.live.session().event_positions(),
                        self.live.session().event_positions_3d(),
                        listener.center,
                        listener.half_extent_units[0],
                        listener_3d,
                        |key, ev| strings.optional_event(key, ev),
                    );
                    let errs = strings.errors();
                    drop(strings);
                    self.ui.log_string_errors(errs);
                }
                self.meter.audio(nanos_since(started));
            }
            self.observe_announcements(&listener, listener_3d);
            let started = Instant::now();
            let draw_tok = self.recorder.enter("draw");
            self.redraw_profiled();
            self.recorder.exit(draw_tok);
            let draw_ns = nanos_since(started);
            self.meter.draw(draw_ns);
            self.profiler.record_from(
                self.live.session().tick_index(),
                tick_ns.saturating_add(draw_ns),
                &mut self.recorder,
            );
            if self.replay.is_none() {
                let events = self.live.session().events().to_vec();
                self.run_saves(&events, None);
            }
            if self.touch.is_adjusting() {
                break;
            }
            if scale > 1 && G::tick_scale(self.live.session().state()) <= 1 {
                break;
            }
        }
        let quick = self.saves.as_mut().and_then(|s| s.quick.take());
        self.run_saves(&[], quick);
        if let Some(saves) = self.saves.as_mut() {
            for (action, outcome) in saves.writer.finished(false) {
                let [title, line] = toast_lines(action, outcome.as_ref());
                self.toasts.push_message(title, line);
            }
            for [title, line] in saves.writer.notes() {
                self.toasts.push_message(title, line);
            }
        }
        self.toasts.advance(elapsed_ns);
        self.ui.host_mut().env.last_input = self.platform.last_input;
        if let Some(capture) = self.ui.frame::<G>(self.live.session().state(), ms) {
            self.input.push(input::HostEvent::Capture(capture));
        }
        self.push_a11y_tree();
        let started = Instant::now();
        self.limit_drawing(elapsed_ns);
        let drawn = self.draw(frac);
        self.speed_frame(now, elapsed_ns, matches!(drawn, Ok(true)));
        if let (Some(cost), Some(g)) = (self.cost.as_mut(), self.gfx.as_mut()) {
            let shown = matches!(drawn, Ok(true));
            cost.frame(elapsed_ns, shown, |times| {
                g.composer.take_gpu_times(&g.gpu, times);
            });
        }
        match drawn {
            Ok(true) => {
                self.meter.draw(nanos_since(started));
                self.stats.record(elapsed_ns);
                self.meter.frame(elapsed_ns);
            }
            Ok(false) => self.meter.skip_frame(),
            Err(e) => {
                self.error = Some(e);
                el.exit();
                return;
            }
        }
        self.limits.drew();
        el.set_control_flow(self.sleep(now));
        self.frames += 1;
        if self.frames.is_multiple_of(TITLE_EVERY) {
            self.update_title();
            #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
            let taken = self.tools_read_config();
            #[cfg(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))]
            let taken = false;
            match self
                .watch_config
                .as_mut()
                .filter(|_| !taken)
                .and_then(|w| w.poll_new_config::<G>(self.live.config()))
            {
                Some(Ok(config)) => match self.live.replace_config(config) {
                    Ok(()) => {
                        self.begin_tick();
                        println!("config reloaded; restarted at tick 0");
                    }
                    Err(e) => eprintln!("config not reloaded: {e}"),
                },
                Some(Err(e)) => eprintln!("config not reloaded: {e:#}"),
                None => {}
            }
            #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
            self.poll_shaders();
            #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
            self.poll_assets();
            match self.ui.host_mut().poll_theme() {
                Some(Ok(())) => println!("ui theme reloaded"),
                Some(Err(e)) => eprintln!("ui theme not reloaded: {e}"),
                None => {}
            }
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

    /// Acts on the save, load and delete requests among `events` and on a quick-save key: a save is made here and
    /// written on the writer thread; a load waits for pending writes, then replaces the session; a delete waits for
    /// pending writes, then empties the slot, with a toast only if it fails.
    fn run_saves(&mut self, events: &[game::Event], quick: Option<QuickKey>) {
        let Some(mut saves) = self.saves.take() else {
            return;
        };
        for action in save_actions(events, saves.hook.slots(), quick) {
            let outcome = match action {
                SaveAction::Save(slot) => {
                    let now = web_time::SystemTime::now()
                        .duration_since(web_time::UNIX_EPOCH)
                        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
                    match saves.hook.encode(slot, self.live.session(), now) {
                        Ok((text, info)) => {
                            saves.writer.send(action, text, info);
                            continue;
                        }
                        Err(e) => Err(e),
                    }
                }
                SaveAction::Load(slot) => {
                    for (done, outcome) in saves.writer.finished(true) {
                        let [title, line] = toast_lines(done, outcome.as_ref());
                        self.toasts.push_message(title, line);
                    }
                    saves
                        .hook
                        .load(slot, load_snapshot_every::<G>())
                        .and_then(|(session, info)| {
                            self.replace_session(session)
                                .map(|()| info)
                                .map_err(|e| game::save::SaveError::Refused(refusal(e)))
                        })
                }
                SaveAction::Delete(slot) => {
                    for (done, outcome) in saves.writer.finished(true) {
                        let [title, line] = toast_lines(done, outcome.as_ref());
                        self.toasts.push_message(title, line);
                    }
                    match saves.hook.delete(slot) {
                        Ok(_) => continue,
                        Err(e) => Err(e),
                    }
                }
                SaveAction::UnknownSlot(_) => Err(game::save::SaveError::BadSlotName),
            };
            let [title, line] = toast_lines(action, outcome.as_ref());
            self.toasts.push_message(title, line);
        }
        self.saves = Some(saves);
    }

    /// Puts a loaded `session` in place of the running one through the live session, then resets what belongs to
    /// a session as a new one does and applies its audio settings.
    fn replace_session(&mut self, session: Session<G>) -> Result<(), game::session::SessionError> {
        self.live.load(session)?;
        #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
        if let Some(tools) = self.tools.as_mut() {
            let watch = self.watch_config.as_ref();
            tools.window.save_loaded(&mut self.live, watch);
        }
        self.live.take_cycled();
        self.reset_session_state();
        #[cfg(feature = "audio")]
        if let (Some(audio), Some(settings)) = (
            self.audio.as_mut(),
            G::audio_settings(self.live.session().state()),
        ) {
            apply_shell_settings(audio, settings);
        }
        Ok(())
    }

    /// Applies the shader files that changed since the last poll, between frames, and says what each change did.
    /// While a watch is active, failed materials draw as the error material.
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
    fn poll_shaders(&mut self) {
        use crate::shader_watch::ShaderEvent;
        let (Some(watch), Some(g)) = (self.shader_watch.as_mut(), self.gfx.as_mut()) else {
            return;
        };
        g.composer.show_material_errors(true);
        let dir = watch.dir().display().to_string();
        for event in watch.poll(g.composer.shaders_mut()) {
            match event {
                ShaderEvent::Replaced(name) => println!("shader reloaded: {dir}/{name}.wgsl"),
                ShaderEvent::Rejected(e) => eprintln!("shader not reloaded: {e}"),
                ShaderEvent::Reverted(name) => {
                    println!("shader {name} back to the embedded source")
                }
            }
        }
    }

    /// Swaps in the atlas pages and sounds whose files changed since the last poll, between frames, and says what
    /// each change did. Nothing here reaches the session.
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
    fn poll_assets(&mut self) {
        use crate::asset_watch::AssetEvent;
        let Some(watch) = self.asset_watch.as_mut() else {
            return;
        };
        let dir = watch.dir().display().to_string();
        for event in watch.poll() {
            match event {
                AssetEvent::Pages(pages) => {
                    let Some(g) = self.gfx.as_mut() else { continue };
                    match g.composer.replace_atlas_pages(pages) {
                        Ok(()) => println!("images reloaded: {dir}/packed"),
                        Err(e) => eprintln!("images not reloaded: {e:#}"),
                    }
                }
                AssetEvent::PagesUnreadable(message) => eprintln!("images not reloaded: {message}"),
                #[cfg(feature = "audio")]
                AssetEvent::Sound { name, bytes } => {
                    let Some(audio) = self.audio.as_mut() else {
                        continue;
                    };
                    match audio.load_sound_bytes(&name, &bytes) {
                        Ok(()) => println!("sound reloaded: {name}"),
                        Err(e) => eprintln!("sound {name} not reloaded: {e}"),
                    }
                }
                #[cfg(not(feature = "audio"))]
                AssetEvent::Sound { .. } => {}
                AssetEvent::SoundUnreadable { name, message } => {
                    eprintln!("sound {name} not reloaded: {message}")
                }
            }
        }
    }

    fn draw(&mut self, t: f32) -> anyhow::Result<bool> {
        let captions = self.caption_lines();
        let tools_open = self.tools_open();
        let Some(g) = self.gfx.as_mut() else {
            return Ok(false);
        };
        if g.is_hidden() {
            return Ok(false);
        }
        let (state, tick) = (
            self.live.session().state(),
            self.live.session().tick_index(),
        );
        if !self.debug.is_shown() || !self.debug.is_profiler() {
            self.profiler.invalidate_cache();
        }
        let shown = self.touch.is_shown()
            || self.debug.is_shown()
            || self.console.is_open()
            || self.rewind.as_ref().is_some_and(|r| r.shows())
            || self.toasts.is_shown()
            || !captions.is_empty()
            || self.speed.is_some()
            || tools_open;
        for kind in self
            .one_bit
            .iter_mut()
            .flat_map(|d| d.show::<G>(state, tick))
        {
            eprintln!("one-bit picture: {}", kind.message());
        }
        let base = self.one_bit.as_ref().map_or(&self.curr, |d| d.list());
        // A one-bit picture has no widgets, here as on its device.
        let widgets = self.one_bit.is_none();
        let curr = if shown || (widgets && self.ui.shows()) {
            copy_frame(base, &mut self.overlay);
            if widgets {
                for warning in self.ui.draw::<G>(state, &mut self.overlay) {
                    eprintln!("ui: {warning:?}");
                }
            }
            self.ui.draw_touch(&self.touch, &mut self.overlay);
            if self.debug.is_shown() {
                if self.debug.is_profiler() {
                    self.profiler.cached_summary().draw(&mut self.overlay);
                } else {
                    let items = self.curr.items().len();
                    let stats = self.meter.stats(tick, self.live.session().hash(), items);
                    stats.draw(&mut self.overlay);
                    self.meter.times().draw(&mut self.overlay);
                    let gpu = self.cost.as_ref().and_then(CostMeter::gpu_ns);
                    crate::overlay::draw_gpu_time(gpu, &mut self.overlay);
                }
            }
            if self.console.is_open() {
                self.console.draw_on(&mut self.overlay, G::SCREEN.size);
            }
            if let Some(speed) = self.speed.as_ref() {
                speed.draw_on(&mut self.overlay, G::SCREEN.size);
            }
            if let Some(rewind) = self.rewind.as_ref() {
                rewind.draw_on(&mut self.overlay, G::SCREEN.size);
            }
            self.toasts.draw_on(&mut self.overlay, G::SCREEN.size);
            let env = &self.ui.host().env;
            let (scale, safe) = (env.text_scale, env.safe_area);
            crate::captions::draw_on(&mut self.overlay, &captions, scale, safe, G::SCREEN.size);
            #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
            if let Some(tools) = self.tools.as_mut() {
                tools.window.draw(&mut self.overlay);
            }
            &self.overlay
        } else {
            base
        };
        let mut ghost_3d = None;
        if let Some(rewind) = self.rewind.as_ref()
            && rewind
                .ghost()
                .is_some_and(|g| G::ghost_3d(g.state()).is_some())
        {
            let mut l3 = self.curr_3d.clone();
            rewind.draw_3d_on(&mut l3);
            ghost_3d = Some(l3);
        }
        let curr_3d = ghost_3d.as_ref().unwrap_or(&self.curr_3d);
        let mut frame =
            self.plans
                .frame_3d::<G>(state, [&self.prev, curr], [&self.prev_3d, curr_3d], tick, t);
        if let Some(video) = self.video.as_ref() {
            frame = frame.with_videos(video.frames());
        }
        if let Some(display) = self.one_bit.as_ref() {
            frame = display.frame(curr, tick, G::TICK_RATE);
        }
        g.composer.set_safe_area(self.safe);
        g.present_game(&frame)
    }

    /// The sound captions to draw this frame, oldest first.
    fn caption_lines(&self) -> Vec<String> {
        #[cfg(feature = "audio")]
        if let Some(captions) = self.captions.as_ref() {
            return crate::captions::audio_lines::<G>(captions, self.live.session().state());
        }
        if self.captions_on {
            return self.caption_buf.lines();
        }
        Vec::new()
    }

    fn drain_a11y_actions(&mut self, scrubbing: bool) {
        #[cfg(all(feature = "screen-reader", not(target_arch = "wasm32")))]
        {
            let requests = std::mem::take(&mut self.pending_a11y);
            if requests.is_empty()
                || self.replay.is_some()
                || self.console.is_open()
                || self.suspended
                || scrubbing
            {
                return;
            }
            let state = self.live.session().state();
            let tree = self.ui.a11y_tree::<G>(state, self.announcer.active());
            for req in requests {
                let Some(node) = tree.node(ui::a11y::A11yId(req.target_node.0)) else {
                    continue;
                };
                if let Some(act) = crate::a11y::map_action_request(&req, node) {
                    let _ = self.ui.queue_a11y::<G>(state, node, &act);
                }
            }
        }
        #[cfg(not(all(feature = "screen-reader", not(target_arch = "wasm32"))))]
        let _ = scrubbing;
    }

    fn observe_announcements(
        &mut self,
        listener: &Camera,
        listener_3d: Option<(fixed::WorldPos3, fixed::QuatFx)>,
    ) {
        let _ = listener_3d;
        let emit_live = self.a11y.is_active();
        let capture_captions = self.captions_on;
        if !emit_live && !capture_captions {
            return;
        }
        let events = self.live.session().events();
        let positions = self.live.session().event_positions();
        let positions_3d = self.live.session().event_positions_3d();
        let _ = positions_3d;
        let hw_f = listener.half_extent_units[0];
        let half_width = if hw_f.is_finite() && hw_f > 0.0 {
            fixed::Fx(
                (f64::from(hw_f) * 65536.0)
                    .round()
                    .clamp(0.0, f64::from(i32::MAX)) as i32,
            )
        } else {
            fixed::Fx::ZERO
        };
        let overrides: Vec<Option<Result<Option<game::a11y::SoundSide>, ()>>> = events
            .iter()
            .enumerate()
            .map(|(i, ev)| {
                if !self.audio_owned.contains(ev.kind) {
                    return None;
                }
                #[cfg(not(feature = "audio"))]
                let _ = i;
                #[cfg(feature = "audio")]
                if let Some(sound) = self
                    .audio
                    .as_ref()
                    .and_then(|a| a.config().events.get(ev.kind))
                {
                    return Some(
                        sound
                            .spatial_gain_pan_3d(
                                ev.id,
                                positions.get(&i),
                                positions_3d.get(&i),
                                listener.center,
                                hw_f,
                                listener_3d,
                            )
                            .map(|(_, pan)| audio::captions::side_for_pan(pan))
                            .ok_or(()),
                    );
                }
                None
            })
            .collect();
        let strings = self.ui.strings();
        self.announcer.observe(
            events,
            positions,
            listener.center,
            half_width,
            &strings,
            &overrides,
            emit_live,
            capture_captions,
        );
        let errs = strings.errors();
        drop(strings);
        self.ui.log_string_errors(errs);
        for (text, side) in self.announcer.drain_captions() {
            #[cfg(feature = "audio")]
            if let Some(captions) = self.captions.as_mut() {
                captions.push_line(text, side);
                continue;
            }
            if self.captions_on {
                self.caption_buf.push_line(text, side);
            }
        }
    }

    fn push_a11y_tree(&mut self) {
        #[cfg(all(feature = "screen-reader", not(target_arch = "wasm32")))]
        {
            let Some(size) = self.place.size() else {
                return;
            };
            let phone = cfg!(any(target_os = "ios", target_os = "android"));
            let insets = self.insets;
            let state = self.live.session().state();
            let ui = &mut self.ui;
            let active = self.announcer.active();
            self.a11y.update_if_active(|| {
                let [x, y, bw, bh] = screen_setup::<G>(size, insets, phone).place(size).rect;
                let [fw, fh] = G::SCREEN.size.map(|v| f64::from(v.max(1)));
                let xform = (
                    [f64::from(x), f64::from(y)],
                    [f64::from(bw) / fw, f64::from(bh) / fh],
                );
                (ui.a11y_tree::<G>(state, active), xform)
            });
        }
    }

    /// Reads the crank, the motion sensor and the face camera for a frame. Turning is dropped while the game is not taking input.
    fn read_motion(&mut self, elapsed_ns: u64, dropped: bool) {
        if let Some(crank) = self.crank.as_mut() {
            let dropped = dropped || !self.window_focused;
            crank.frame(self.input.frame_events(), elapsed_ns as f32 / 1e9, dropped);
        }
        if let Some(tilt) = self.mouse_tilt.as_mut() {
            for event in self.input.frame_events() {
                if let input::HostEvent::Device(event) = event {
                    tilt.event(event);
                }
            }
            if let Some(reading) = tilt.reading(elapsed_ns as f32 / 1e9) {
                self.motion.read(reading);
            }
        }
        #[cfg(target_os = "ios")]
        if G::MOTION && self.replay.is_none() && !self.suspended {
            self.read_apple_motion();
        }
        #[cfg(target_os = "ios")]
        if G::FACE && self.replay.is_none() && !self.suspended {
            self.read_apple_face(elapsed_ns as f32 / 1e9);
        }
        #[cfg(target_os = "android")]
        if G::MOTION && self.replay.is_none() && !self.suspended {
            self.read_android_motion();
        }
        if dropped || !self.window_focused {
            self.motion.drop_turning();
        }
    }

    /// Polls Core Motion, and which way up the screen is, since a half turn changes no window size.
    #[cfg(target_os = "ios")]
    fn read_apple_motion(&mut self) {
        let turn = ios_native::scene::interface_orientation();
        if let Some(turn) = turn.and_then(input::ScreenTurn::from_interface_orientation) {
            self.motion.set_turn(turn);
        }
        let sample = ios_native::motion::read().map(|s| input::AppleSample {
            gravity: s.gravity,
            push: s.user_acceleration,
            attitude: s.attitude,
            timestamp: s.timestamp,
        });
        if let Some(reading) = sample.and_then(|s| self.apple_motion.reading(s)) {
            self.motion.read(reading);
        }
    }

    /// Polls ARKit for the player's face, and which way up the screen is.
    #[cfg(target_os = "ios")]
    fn read_apple_face(&mut self, seconds: f32) {
        let turn = ios_native::scene::interface_orientation();
        if let Some(turn) = turn.and_then(input::ScreenTurn::from_interface_orientation) {
            self.face.set_turn(turn);
        }
        let Some(s) = ios_native::face::read() else {
            return self.face.unseen(seconds);
        };
        let reading = self.apple_face.reading(input::AppleFaceSample {
            camera: s.camera,
            face: s.face,
            eyes: s.eyes,
            closed: s.closed,
            timestamp: s.timestamp,
        });
        match reading {
            Some(reading) => self.face.read(reading),
            None => self.face.unseen(seconds),
        }
    }

    /// Takes in the sensors' events since the last frame, and which way up the screen was at the last of them.
    #[cfg(target_os = "android")]
    fn read_android_motion(&mut self) {
        let motion = self.android_motion.get_or_insert_with(|| {
            android_native::motion::listen(true);
            input::AndroidMotion::default()
        });
        let mut events = Vec::new();
        android_native::motion::poll(&mut events);
        for event in &events {
            let sensor = match event.sensor {
                0 => input::AndroidSensor::Gravity,
                1 => input::AndroidSensor::Gyroscope,
                2 => input::AndroidSensor::LinearAcceleration,
                _ => input::AndroidSensor::Accelerometer,
            };
            motion.sample(input::AndroidSample {
                sensor,
                values: event.values,
                nanos: event.nanos,
            });
        }
        let turn = events.last().map(|event| event.rotation);
        if let Some(turn) = turn.and_then(input::ScreenTurn::from_display_rotation) {
            self.motion.set_turn(turn);
        }
        if let Some(reading) = motion.reading() {
            self.motion.read(reading);
        }
    }

    /// Plays the rumbles and the haptic the last tick asked for on the players' pads; one for player one with no pad to
    /// take it plays on the phone (F-160).
    fn send_haptics(&mut self) {
        input::play_haptics(
            self.live.session().events(),
            |player, effect| self.input.rumble(player, effect),
            |haptic| {
                #[cfg(target_os = "ios")]
                match haptic {
                    input::PhoneHaptic::Rumble(r) => {
                        ios_native::haptics::impact(f64::from(r.strength()) / 100.0)
                    }
                    input::PhoneHaptic::Haptic(h) => {
                        ios_native::haptics::play(crate::platform::feedback(h))
                    }
                }
                #[cfg(target_os = "android")]
                match haptic {
                    input::PhoneHaptic::Rumble(r) => {
                        android_native::haptics::vibrate(r.strength(), r.duration_ms())
                    }
                    input::PhoneHaptic::Haptic(h) => {
                        let (effect, r) = (input::android_effect(h), h.rumble());
                        android_native::haptics::tap(effect, r.strength(), r.duration_ms())
                    }
                }
                let _ = haptic;
            },
        );
    }

    /// Starts the pending new session, if any, before a tick's inputs are built.
    fn begin_tick(&mut self) {
        self.live.begin_tick();
        if self.live.take_cycled() {
            self.reset_session_state();
        }
    }

    /// Resets what belongs to a session after a new one started (E4 rule 16): the render plans, both draw lists,
    /// the tick clock's leftover time, and the UI's focus, presses and text editing. The window, audio, bindings,
    /// progress and toasts carry over. The frame's remaining due ticks go to the new session.
    fn reset_session_state(&mut self) {
        if let Some(rewind) = self.rewind.as_mut() {
            rewind.close();
        }
        self.profiler.clear();
        self.motion.drop_turning();
        self.restart_video();
        self.plans = Plans::new::<G>(self.live.session().state());
        self.redraw();
        self.redraw();
        self.clock = TickClock::new(G::TICK_RATE);
        self.announcer.clear();
        if let Some(capture) = self.ui.new_session() {
            self.input.push(input::HostEvent::Capture(capture));
        }
    }

    /// Takes the video events of the step just made.
    fn step_video(&mut self) {
        let Some(video) = self.video.as_mut() else {
            return;
        };
        let session = self.live.session();
        #[cfg(feature = "audio")]
        video.step(
            session.events(),
            session.tick_index(),
            self.audio.as_mut(),
            crate::captions::video_target::<G>(self.captions.as_mut(), session.state()),
        );
        #[cfg(not(feature = "audio"))]
        video.after_tick(session.events(), session.tick_index());
    }

    fn restart_video(&mut self) {
        let Some(video) = self.video.as_mut() else {
            return;
        };
        #[cfg(feature = "audio")]
        video.restart(self.audio.as_mut(), self.captions.as_mut());
        #[cfg(not(feature = "audio"))]
        video.forget();
    }

    fn print_launch_warnings(&mut self) {
        for warning in self.live.take_warnings() {
            eprintln!("profile: {warning}");
        }
        for problem in self.live.take_service_problems() {
            eprintln!("{problem}");
        }
    }

    /// The app left the foreground: the start of a background (E4 rule 12). A repeat keeps the first start.
    fn left_foreground(&mut self) {
        self.live.backgrounded();
        self.background_since.get_or_insert_with(Instant::now);
    }

    /// The app is back: the background's length by this process's clock goes to the live session.
    fn came_back(&mut self) {
        self.motion.drop_turning();
        if let Some(since) = self.background_since.take() {
            self.live.foregrounded(since.elapsed().as_secs());
        }
    }

    /// Moves the current draw list to the previous one, draws the state again and advances the render plans.
    fn redraw(&mut self) {
        std::mem::swap(&mut self.prev, &mut self.curr);
        self.curr.clear();
        let ctx = DrawCtx {
            platform: self.platform,
            view: Some(self.safe_view()),
            record: record(&self.progress),
            screen: self.place.view().map(|w| w.shown),
            window: self.place.view(),
            services: self.live.service_text(),
            tick: self.live.session().tick_index(),
            touch: self.touch.controls(),
            cost: crate::frame_cost::lent(&self.cost, &self.rewind),
            shapes_3d: crate::drawing::shapes_3d::<G>(),
        };
        G::draw_with(self.live.session().state(), &ctx, &mut self.curr);
        std::mem::swap(&mut self.prev_3d, &mut self.curr_3d);
        self.curr_3d.clear();
        G::draw_3d_with(self.live.session().state(), &ctx, &mut self.curr_3d);
        self.plans.advance::<G>(self.live.session().state());
    }

    /// Draws the state again without a tick, for touch controls or a window that changed. The previous lists become
    /// the same ones, so nothing is drawn on the way between two places, and the render plans stay.
    fn redraw_in_place(&mut self) {
        self.curr.clear();
        let ctx = DrawCtx {
            platform: self.platform,
            view: Some(self.safe_view()),
            record: record(&self.progress),
            screen: self.place.view().map(|w| w.shown),
            window: self.place.view(),
            services: self.live.service_text(),
            tick: self.live.session().tick_index(),
            touch: self.touch.controls(),
            cost: crate::frame_cost::lent(&self.cost, &self.rewind),
            shapes_3d: crate::drawing::shapes_3d::<G>(),
        };
        G::draw_with(self.live.session().state(), &ctx, &mut self.curr);
        self.prev.clone_from(&self.curr);
        self.curr_3d.clear();
        G::draw_3d_with(self.live.session().state(), &ctx, &mut self.curr_3d);
        self.prev_3d.clone_from(&self.curr_3d);
    }

    /// Like [`redraw`], attaching the runner's scope recorder to `self.curr` for `draw` scopes.
    fn redraw_profiled(&mut self) {
        std::mem::swap(&mut self.prev, &mut self.curr);
        self.curr.clear();
        let ctx = DrawCtx {
            platform: self.platform,
            view: Some(self.safe_view()),
            record: record(&self.progress),
            screen: self.place.view().map(|w| w.shown),
            window: self.place.view(),
            services: self.live.service_text(),
            tick: self.live.session().tick_index(),
            touch: self.touch.controls(),
            cost: crate::frame_cost::lent(&self.cost, &self.rewind),
            shapes_3d: crate::drawing::shapes_3d::<G>(),
        };
        let state = self.live.session().state();
        self.curr
            .with_profiler(&mut self.recorder, |out| G::draw_with(state, &ctx, out));
        std::mem::swap(&mut self.prev_3d, &mut self.curr_3d);
        self.curr_3d.clear();
        G::draw_3d_with(state, &ctx, &mut self.curr_3d);
        self.plans.advance::<G>(self.live.session().state());
    }

    /// Whether an on-demand tool or their list is up.
    fn tools_open(&self) -> bool {
        #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
        return self.tools.as_ref().is_some_and(|t| t.window.is_open());
        #[cfg(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))]
        false
    }

    /// Whether the keys are an on-demand tool's.
    #[cfg(not(target_arch = "wasm32"))]
    fn tools_have_keys(&self) -> bool {
        #[cfg(not(any(target_os = "ios", target_os = "android")))]
        return self.tools.as_ref().is_some_and(|t| t.window.has_keys());
        #[cfg(any(target_os = "ios", target_os = "android"))]
        false
    }

    fn sync_cursor_grab(&mut self) {
        let state = self.live.session().state();
        let mode = G::pointer_3d(state);
        let scrubbing = self.rewind.as_ref().is_some_and(|r| r.is_scrubbing());
        let locked = self.replay.is_none()
            && self.window_focused
            && !self.console.is_open()
            && !self.tools_open()
            && !scrubbing
            && !self.ui.shows()
            && mode == Some(game::d3::PointerMode3d::LockedLook);
        self.input.set_pointer_mode(mode, locked);
        if locked != self.cursor_locked {
            self.cursor_locked = locked;
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(g) = self.gfx.as_ref() {
                use winit::{error::ExternalError, window::CursorGrabMode};
                if locked {
                    if let Err(ExternalError::NotSupported(_)) =
                        g.window.set_cursor_grab(CursorGrabMode::Locked)
                    {
                        let _ = g.window.set_cursor_grab(CursorGrabMode::Confined);
                    }
                    g.window.set_cursor_visible(false);
                } else {
                    let _ = g.window.set_cursor_grab(CursorGrabMode::None);
                    g.window.set_cursor_visible(true);
                }
            }
        }
    }

    /// The safe part of the world view as the window shows the current state (M-30); empty before the window opens.
    fn safe_view(&self) -> SafeView {
        let Some(size) = self.place.size() else {
            return SafeView::default();
        };
        let view = G::view(self.live.session().state());
        let camera = pointer_camera_in(&self.plans.curr, &view, size, self.safe);
        crate::platform::safe_view(&camera, view.center, self.safe)
    }

    /// One tick with `buttons::BACKGROUNDED` held, so the game sees the app leave (it pauses); recorded like any
    /// input, so a replay pauses at the same tick. Nothing when playing a replay, which has its own.
    fn background_tick(&mut self) {
        if self.replay.is_some() || self.gfx.is_none() {
            return;
        }
        let viewport = self.viewport();
        self.begin_tick();
        let state = self.live.session().state();
        let camera = pointer_camera_in(&self.plans.curr, &G::view(state), viewport, self.safe);
        let mut inputs = self.input.take_tick_inputs(&camera, G::mouse_space(state));
        inputs.players[0].buttons |= game::buttons::BACKGROUNDED;
        self.ui.withhold(&mut inputs);
        if let Some(rewind) = self.rewind.as_mut() {
            rewind.close();
        }
        self.live.step(&inputs);
        self.print_launch_warnings();
        self.redraw();
    }

    /// The window's size in pixels, or the last one it had while it has no area.
    fn viewport(&self) -> [u32; 2] {
        self.place.size().unwrap_or([1280, 720])
    }

    /// Takes in the window as it is now: the only path for a resize, insets, a turn, a fold or a new surface (resize and fold
    /// contract, rule 4). The composer, every pointer mapper and the UI get the game's screen as it is placed (E5), the
    /// fingers let go if it moved under them, and the state is drawn again without a tick. Call it before input is read.
    fn follow_window(&mut self) {
        #[cfg(target_os = "ios")]
        self.hold_turn();
        self.read_insets();
        let fold = self.read_fold();
        let Some(g) = self.gfx.as_mut() else {
            return;
        };
        let phone = cfg!(any(target_os = "ios", target_os = "android"));
        let (size, setup) = (g.size, screen_setup::<G>(g.size, self.insets, phone));
        let change = self.place.update(setup, size, fold);
        if change == WindowChange::None {
            return;
        }
        self.limits.window_changed();
        g.composer.set_screen(setup);
        self.input.set_viewport(size);
        self.input.set_screen(setup);
        self.touch.set_viewport(size);
        self.touch.set_screen(setup);
        self.ui.set_viewport(size);
        self.ui.set_screen(setup);
        #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
        if let Some(tools) = self.tools.as_mut() {
            tools.window.set_screen(setup);
        }
        self.platform.safe_area = self.place.safe_area();
        if change == WindowChange::Moved {
            self.widget_touches.extend(self.touch.cancel_others());
            self.touch.let_go();
            self.pointer.let_go();
            self.motion.drop_turning();
            // Opening a folding phone turns the half that holds the sensor.
            #[cfg(target_os = "ios")]
            self.apple_motion.restart();
        }
        self.redraw_in_place();
    }

    /// Asks an iPad to keep the screen still while a game with `Game::MOTION` is played.
    #[cfg(target_os = "ios")]
    fn hold_turn(&self) {
        use ios_native::scene;
        if G::MOTION && self.replay.is_none() && !scene::is_phone() {
            let turn = scene::interface_orientation();
            let turn = turn.and_then(input::ScreenTurn::from_interface_orientation);
            scene::hold_orientation(crate::window::holds_turn(true, G::ORIENTATION, turn));
        }
    }

    /// Where the screen folds, in drawable pixels, and whether it is bent (iOS 27.1 and later); none elsewhere.
    fn read_fold(&self) -> Option<([i32; 4], bool)> {
        #[cfg(target_os = "ios")]
        if let Some(fold) = ios_native::scene::fold() {
            let scale = ios_native::scene::safe_area_insets()?.scale;
            return Some((crate::platform::fold_strip(fold.frame, scale)?, fold.active));
        }
        None
    }

    /// Reads the window's insets (iOS); zero elsewhere.
    fn read_insets(&mut self) {
        #[cfg(target_os = "ios")]
        if let Some(g) = self.gfx.as_ref() {
            if g.size[0] == 0 || g.size[1] == 0 {
                return;
            }
            let insets = if let Some(uikit) = ios_native::scene::safe_area_insets() {
                let phone = ios_native::scene::is_phone();
                crate::platform::settle_insets(uikit.points, uikit.size, phone)
                    .map(|v| (v.max(0.0) * uikit.scale).round() as u32)
            } else {
                let w = &g.window;
                let (Ok(inner), Ok(outer)) = (w.inner_position(), w.outer_position()) else {
                    return;
                };
                let (inner_size, outer_size) = (w.inner_size(), w.outer_size());
                let [sx, sy] = [
                    f64::from(g.size[0]) / f64::from(outer_size.width.max(1)),
                    f64::from(g.size[1]) / f64::from(outer_size.height.max(1)),
                ];
                let left = (inner.x - outer.x).max(0) as f64;
                let top = (inner.y - outer.y).max(0) as f64;
                let right =
                    (f64::from(outer_size.width) - f64::from(inner_size.width) - left).max(0.0);
                let bottom =
                    (f64::from(outer_size.height) - f64::from(inner_size.height) - top).max(0.0);
                [top * sy, bottom * sy, left * sx, right * sx].map(|v| v.round() as u32)
            };
            if insets != self.insets {
                eprintln!("insets {insets:?} on {:?}", g.size);
            }
            self.insets = insets;
            self.safe = crate::platform::safe_fractions(g.size, insets);
        }
        #[cfg(target_os = "android")]
        if let Some(g) = self.gfx.as_ref() {
            let insets = android_native::insets::current();
            if insets != self.insets {
                android_native::app::log_info(&format!("insets {insets:?} on {:?}", g.size));
            }
            self.insets = insets;
            self.safe = crate::platform::safe_fractions(g.size, insets);
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn push_desktop_event(&mut self, el: &ActiveEventLoop, event: &WindowEvent) {
        if let WindowEvent::ModifiersChanged(mods) = event {
            let s = mods.state();
            self.console
                .sync_modifiers(s.shift_key(), s.control_key(), s.alt_key(), s.super_key());
            if let Some(rewind) = self.rewind.as_mut() {
                rewind.set_shift(s.shift_key());
            }
            #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
            if let Some(tools) = self.tools.as_mut() {
                tools.window.set_shift(s.shift_key());
            }
            return;
        }
        if let WindowEvent::Ime(ime) = event {
            if !self.console.is_open() {
                self.input.push_text(TextReport::from_ime(ime));
            }
            return;
        }
        if let WindowEvent::KeyboardInput { event: key_ev, .. } = event {
            let down = key_ev.state == winit::event::ElementState::Pressed;
            if let winit::keyboard::PhysicalKey::Code(
                code @ (KeyCode::SuperLeft | KeyCode::SuperRight),
            ) = key_ev.physical_key
            {
                self.console.set_super_key(code == KeyCode::SuperLeft, down);
                if self.console.is_open() {
                    return;
                }
            } else {
                let mapped_key = match key_ev.physical_key {
                    winit::keyboard::PhysicalKey::Code(code) => {
                        #[cfg(target_os = "android")]
                        let code = if code == KeyCode::BrowserBack {
                            KeyCode::Escape
                        } else {
                            code
                        };
                        crate::input::desktop::key_code(code)
                    }
                    _ => None,
                };
                if down && mapped_key == Some(input::KeyCode::Escape) && self.touch.is_adjusting() {
                    self.touch.finish();
                    return;
                }
                let consumed = route_dev_key(
                    &mut self.console,
                    &mut self.debug,
                    &self.profiler,
                    &mut self.console_opened,
                    DevKeyEvent {
                        key: mapped_key,
                        down,
                        repeat: key_ev.repeat,
                        text: key_ev.text.as_deref(),
                        ui_editing: self.ui.host().editing(),
                    },
                    ConsoleTarget::Desktop,
                    self.live.session(),
                );
                if !self.debug.is_shown() || !self.debug.is_profiler() {
                    self.profiler.invalidate_cache();
                }
                if consumed {
                    return;
                }
                #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
                if let (Some(tools), Some(code)) = (self.tools.as_mut(), mapped_key)
                    && tools.window.handle_key(code, down, key_ev.repeat)
                {
                    return;
                }
                // Its bar's arrows and Enter are the tools' while they have the keyboard.
                let mapped_key = mapped_key
                    .filter(|key| *key == crate::rewind::REWIND_KEY || !self.tools_have_keys());
                if let (Some(rewind), Some(code)) = (self.rewind.as_mut(), mapped_key)
                    && rewind.handle_key(&mut self.live, code, down)
                {
                    // Show the state the cursor moved to, without interpolating from the one before.
                    self.redraw();
                    self.redraw();
                    return;
                }
            }
        }
        let Some(report) = window_input(event) else {
            return;
        };
        if self.console.is_open()
            && matches!(
                report,
                WindowInput::MouseButton { .. }
                    | WindowInput::WheelLines(_)
                    | WindowInput::WheelPixels(_)
            )
        {
            return;
        }
        #[cfg(target_os = "android")]
        let report = match report {
            WindowInput::Key {
                code: KeyCode::BrowserBack,
                down,
                repeat,
            } => WindowInput::Key {
                code: KeyCode::Escape,
                down,
                repeat,
            },
            other => other,
        };
        if let WindowInput::Key {
            down: true,
            repeat: false,
            ..
        } = report
            && let WindowEvent::KeyboardInput { event, .. } = event
            && let Some(text) = &event.text
            && !text.is_empty()
        {
            self.input.push_text(TextReport::Key(text.to_string()));
        }
        #[cfg(feature = "audio")]
        if let Some(audio) = self.audio.as_mut()
            && matches!(
                report,
                WindowInput::Key {
                    down: true,
                    repeat: false,
                    ..
                } | WindowInput::MouseButton { down: true, .. }
            )
        {
            audio.unlock();
        }
        if let WindowInput::Key {
            code,
            down: true,
            repeat: false,
        } = report
            && code == KeyCode::Escape
            && self.escape_quits
            // The tools say when it was not theirs.
            && !self.tools_open()
            && !self.ui.host().editing()
        {
            el.exit();
            return;
        }
        if let WindowInput::Key {
            code,
            down: true,
            repeat: false,
        } = report
            && code == crate::bug_report::REPORT_KEY
            && let Some(dir) = &self.bug_reports
        {
            let quality = self.gfx.as_ref().map(|g| g.composer.quality());
            if let Err(e) = crate::bug_report::save_with_videos(
                self.live.session(),
                dir,
                quality,
                crate::screenshot::Look {
                    videos: self.videos_dir.as_deref(),
                    ui: Some(self.ui.host()),
                },
            ) {
                eprintln!("bug report not saved: {e:#}");
            }
            return;
        }
        // F5 and F8 quick-save and quick-load when the game's saves are on and allow them; they never reach the game.
        if let WindowInput::Key {
            code,
            down: true,
            repeat: false,
        } = report
            && self.replay.is_none()
            && !self.ui.host().editing()
            && let Some(saves) = self.saves.as_mut()
            && let Some(quick) = QuickKey::from_key(code, saves.quick_allowed)
        {
            saves.quick = Some(quick);
            return;
        }
        self.desktop.push(report);
    }

    fn update_title(&self) {
        if cfg!(any(target_os = "ios", target_os = "android")) {
            return;
        }
        let Some(g) = &self.gfx else { return };
        let state = self.live.session().state_json().unwrap_or_default();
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

impl<G: Game> ApplicationHandler<RunnerEvent> for GameRunner<G> {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        // Both at the start and on coming back: a player who only looks or tilts must not lose the screen.
        self.keep_awake();
        self.limits.came_back();
        if self.gfx.is_some() {
            self.suspended = false;
            self.came_back();
            self.resume_pending = self.replay.is_none();
            self.last_frame = Instant::now();
            #[cfg(all(target_os = "ios", feature = "audio"))]
            self.audio_session(Some(audio::SessionEvent::Foreground));
            #[cfg(all(target_os = "android", feature = "audio"))]
            self.android_audio_session(Some(audio::SessionEvent::Foreground));
            return;
        }
        let returning = std::mem::replace(&mut self.suspended, false);
        let attrs = Window::default_attributes()
            .with_title(G::NAME)
            .with_resizable(true)
            .with_visible(false);
        // On iOS and Android the window is the whole screen; a requested size would shrink or overflow it.
        #[cfg(not(any(target_os = "ios", target_os = "android")))]
        let attrs = {
            let [w, h] = crate::platform::window_size(G::SCREEN).map(f64::from);
            let [mw, mh] = crate::platform::window_min_size(G::SCREEN).map(f64::from);
            attrs
                .with_inner_size(LogicalSize::new(w, h))
                .with_min_inner_size(LogicalSize::new(mw, mh))
        };
        // The game's orientation (M-31), with the status bar and home indicator hidden and the screen edges given to
        // the game first.
        #[cfg(target_os = "ios")]
        let attrs = {
            use winit::platform::ios::{ScreenEdge, ValidOrientations, WindowAttributesExtIOS};
            let orientations = match G::ORIENTATION {
                game::platform::Orientation::Landscape => ValidOrientations::Landscape,
                game::platform::Orientation::Portrait => ValidOrientations::Portrait,
            };
            attrs
                .with_valid_orientations(orientations)
                .with_prefers_home_indicator_hidden(true)
                .with_prefers_status_bar_hidden(true)
                .with_preferred_screen_edges_deferring_system_gestures(ScreenEdge::ALL)
        };
        let made = el
            .create_window(attrs)
            .map_err(anyhow::Error::from)
            .and_then(|w| {
                let w = Arc::new(w);
                #[cfg(all(feature = "screen-reader", not(target_arch = "wasm32")))]
                if let Some(proxy) = self.a11y_proxy.clone() {
                    self.a11y.attach(el, &w, proxy);
                }
                #[cfg(not(any(target_os = "ios", target_os = "android")))]
                {
                    w.set_visible(true);
                    w.focus_window();
                }
                if self.speed.is_some() || self.cost.is_some() {
                    Gfx::timed(w, G::shaders(), self.quality)
                } else {
                    Gfx::with_shaders(w, false, G::shaders(), self.quality)
                }
            });
        match made {
            Ok(g) => {
                self.gfx = Some(g);
                self.place.forget();
                #[cfg(not(any(
                    target_arch = "wasm32",
                    target_os = "ios",
                    target_os = "android"
                )))]
                self.poll_shaders();
                #[cfg(not(any(
                    target_arch = "wasm32",
                    target_os = "ios",
                    target_os = "android"
                )))]
                self.poll_assets();
                self.last_frame = Instant::now();
                self.follow_window();
                if returning {
                    self.came_back();
                    self.resume_pending = self.replay.is_none();
                    #[cfg(all(target_os = "android", feature = "audio"))]
                    self.android_audio_session(Some(audio::SessionEvent::Foreground));
                }
                // Put the window in the UIKit window scene, which apps built with the iOS 27 SDK need (F-155).
                #[cfg(target_os = "ios")]
                {
                    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
                    match self
                        .gfx
                        .as_ref()
                        .map(|g| g.window.window_handle().map(|h| h.as_raw()))
                    {
                        Some(Ok(RawWindowHandle::UiKit(h))) => {
                            ios_native::scene::set_view(h.ui_view)
                        }
                        _ => eprintln!("no UIKit view for the game window"),
                    }
                    self.follow_window();
                }
                // Apple's on-screen controller, for trying the controller path without a real pad (F-145).
                #[cfg(target_os = "ios")]
                if std::env::var_os("LINTERNA_VIRTUAL_PAD").is_some()
                    && !ios_native::pads::show_virtual_controller()
                {
                    eprintln!("the virtual game controller is not available");
                }
            }
            Err(e) => {
                // iOS ignores `exit`, so say why the screen stays empty.
                eprintln!("could not open the game window: {e:#}");
                #[cfg(target_os = "android")]
                android_native::app::log_error(&format!("could not open the game window: {e:#}"));
                self.error = Some(e);
                el.exit();
            }
        }
    }

    fn suspended(&mut self, _el: &ActiveEventLoop) {
        self.background_tick();
        self.left_foreground();
        self.limits.left_screen();
        self.suspended = true;
        self.motion.stop();
        self.face.stop();
        #[cfg(target_os = "ios")]
        {
            ios_native::motion::stop();
            ios_native::face::stop();
            self.apple_motion.restart();
        }
        #[cfg(target_os = "android")]
        if self.android_motion.take().is_some() {
            android_native::motion::listen(false);
        }
        self.touch.leave();
        self.pointer.release_all();
        #[cfg(target_os = "ios")]
        {
            let mut released = Vec::new();
            self.keyboard.release_all(&mut released);
            released.into_iter().for_each(|e| self.input.push_device(e));
        }
        #[cfg(all(target_os = "ios", feature = "audio"))]
        self.audio_session(Some(audio::SessionEvent::Background));
        #[cfg(all(target_os = "android", feature = "audio"))]
        self.android_audio_session(Some(audio::SessionEvent::Background));
        // Android destroys the ANativeWindow on TerminateWindow; drop the surface and adapter before returning.
        #[cfg(target_os = "android")]
        {
            #[cfg(feature = "screen-reader")]
            self.a11y.detach_window();
            self.gfx = None;
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        #[cfg(all(feature = "screen-reader", not(target_arch = "wasm32")))]
        if let Some(gfx) = self.gfx.as_ref() {
            self.a11y.process_event(&gfx.window, &event);
        }
        match &event {
            WindowEvent::Touch(t) => {
                if self.console.is_open() {
                    return;
                }
                let phase = match t.phase {
                    winit::event::TouchPhase::Started => TouchPhase::Start,
                    winit::event::TouchPhase::Moved => TouchPhase::Move,
                    winit::event::TouchPhase::Ended => TouchPhase::End,
                    winit::event::TouchPhase::Cancelled => TouchPhase::Cancel,
                };
                let px = [t.location.x as f32, t.location.y as f32];
                let state = self.live.session().state();
                // Without touch controls the finger is the mouse, for widgets too.
                let on_widget = |px| !G::TOUCH.is_pointer() && self.ui.takes_touch::<G>(state, px);
                let finger = self.touch.finger((t.id, phase, px), on_widget);
                match G::TOUCH {
                    _ if finger == input::Finger::Adjusting => {}
                    _ if finger == input::Finger::Game => {
                        let id = t.id;
                        (self.widget_touches).push(input::DeviceEvent::Touch { id, phase, px });
                    }
                    TouchMode::Controls | TouchMode::Pinball => {}
                    TouchMode::DualControls => self.pointer.contact(t.id, phase, px),
                    TouchMode::Pointer | TouchMode::PointerAndPinch | TouchMode::Fingers => {
                        if let Some(gfx) = self.gfx.as_ref() {
                            self.pointer.set_scale(gfx.window.scale_factor() as f32);
                        }
                        self.pointer.contact(t.id, phase, px);
                    }
                }
                self.platform.last_input = InputKind::Touch;
                #[cfg(feature = "audio")]
                if let Some(audio) = self.audio.as_mut() {
                    audio.unlock();
                }
                return;
            }
            WindowEvent::Focused(false) => {
                self.window_focused = false;
                #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
                if let Some(tools) = self.tools.as_mut() {
                    tools.window.set_shift(false);
                }
                self.sync_cursor_grab();
                self.console.reset_modifiers();
                self.debug.reset_held();
                self.touch.leave();
                self.pointer.release_all();
                self.left_foreground();
            }
            WindowEvent::Focused(true) => {
                self.window_focused = true;
                self.sync_cursor_grab();
                self.came_back();
            }
            WindowEvent::CloseRequested => {
                #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
                if let Some(tools) = self.tools.as_mut()
                    && !tools.window.ask_quit()
                {
                    return;
                }
                el.exit();
                return;
            }
            WindowEvent::Resized(s) => {
                if let Some(g) = self.gfx.as_mut() {
                    g.resize([s.width, s.height]);
                }
                self.follow_window();
                return;
            }
            _ => {}
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.push_desktop_event(el, &event);
        #[cfg(target_arch = "wasm32")]
        let _ = (&event, self.escape_quits);
    }

    fn user_event(&mut self, _el: &ActiveEventLoop, event: RunnerEvent) {
        #[cfg(all(feature = "screen-reader", not(target_arch = "wasm32")))]
        {
            let RunnerEvent::AccessKit(event) = event;
            let Some(gfx) = self.gfx.as_ref() else {
                return;
            };
            if event.window_id != gfx.window.id() {
                return;
            }
            match event.window_event {
                accesskit_winit::WindowEvent::InitialTreeRequested => self.a11y.set_active(true),
                accesskit_winit::WindowEvent::AccessibilityDeactivated => {
                    self.a11y.set_active(false)
                }
                accesskit_winit::WindowEvent::ActionRequested(req) => {
                    let scrubbing = self.rewind.as_ref().is_some_and(|r| r.is_scrubbing());
                    if self.replay.is_none()
                        && !self.console.is_open()
                        && !self.suspended
                        && !scrubbing
                    {
                        self.pending_a11y.push(req);
                    }
                }
            }
        }
        #[cfg(not(all(feature = "screen-reader", not(target_arch = "wasm32"))))]
        match event {}
    }

    fn device_event(
        &mut self,
        _el: &ActiveEventLoop,
        _id: winit::event::DeviceId,
        event: winit::event::DeviceEvent,
    ) {
        #[cfg(not(target_arch = "wasm32"))]
        if let winit::event::DeviceEvent::MouseMotion { delta: (dx, dy) } = event
            && self.window_focused
            && self.cursor_locked
        {
            self.desktop.push(WindowInput::RawMouseDelta([dx, dy]));
        }
        #[cfg(target_arch = "wasm32")]
        let _ = event;
    }

    /// The loop ends, also when the system closes the app, after which nothing else runs.
    fn exiting(&mut self, _el: &ActiveEventLoop) {
        #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
        if let Some(tools) = self.tools.take() {
            tools.window.finish();
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if self.suspended {
            el.set_control_flow(ControlFlow::Wait);
        } else if self.gfx.is_some() {
            match self.frame_due() {
                true => self.frame(el),
                false => el.set_control_flow(self.sleep(Instant::now())),
            }
        }
    }
}

/// Opens a window and plays `session` with custom bindings, optional audio, and frame limit. Escape quits
/// unless the game owns it ([`Game::ESCAPE`]).
pub fn play_with<G: Game>(session: Session<G>, opts: PlayOptions) -> anyhow::Result<()> {
    play_to_end(session, opts).map(|_| ())
}

/// Like [`play_with`], returning the final session after the window closes normally.
pub fn play_to_end<G: Game>(session: Session<G>, opts: PlayOptions) -> anyhow::Result<Session<G>> {
    play_configured(session, opts, None)
}

/// Whether Escape closes the window for `G`: true unless the game sets [`Game::ESCAPE`] to
/// [`EscapeKey::Back`].
pub fn escape_quits<G: Game>() -> bool {
    G::ESCAPE == EscapeKey::Quits
}

/// The bindings the window plays `G` with: `map`, plus Escape on player one's Back when the game owns Escape.
pub fn window_bindings<G: Game>(map: ActionMap) -> Result<ActionMap, BindingsError> {
    match G::ESCAPE {
        EscapeKey::Quits => Ok(map),
        EscapeKey::Back => shell_bindings(map),
    }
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

/// Adds Escape to player 1's Back action in the shared desktop map.
pub fn shell_input_map(map: ActionMap) -> Result<input::ActionMap, BindingsError> {
    runner_input_map(&shell_bindings(map)?)
}

/// Imports a legacy desktop session map into the shared runner map.
pub fn runner_input_map(map: &ActionMap) -> Result<input::ActionMap, BindingsError> {
    input::import_legacy(map)
}

/// Plays a shell and returns its final session for saving after the window closes. The shell owns Escape, which
/// pauses play and goes back in its menus.
pub fn play_shell<G: Game>(
    session: Session<Shell<G>>,
    opts: PlayOptions,
) -> anyhow::Result<Session<Shell<G>>> {
    shell_screen_check::<G>().map_err(anyhow::Error::msg)?;
    play_configured(session, opts, None)
}

/// Like [`play_with`], with the game's progress saves: save and load requests from `tick` and the quick-save keys
/// act on `saves` (see `runtime::game_saves`).
pub fn play_with_saves<G: Game>(
    session: Session<G>,
    opts: PlayOptions,
    saves: Option<Box<dyn SaveHook<G>>>,
) -> anyhow::Result<()> {
    play_configured(session, opts, saves).map(|_| ())
}

/// Whether `Shell<G>` can run `G`: only on the landscape screen, since the shell's menus are the immediate-mode
/// `game::Ui`, which lays out on 1280 by 720 inside the hashed state (E5). `play_shell` and the app's shell path
/// refuse other screens with this message.
pub fn shell_screen_check<G: Game>() -> Result<(), String> {
    match G::SCREEN == game::Screen::LANDSCAPE {
        true => Ok(()),
        false => Err(format!(
            "{} uses a custom screen sized {} by {}. The shell requires the default 1280 by 720 \
             Screen::LANDSCAPE. Use linterna::play in Rust or omit --shell on the command line.",
            G::NAME,
            G::SCREEN.size[0],
            G::SCREEN.size[1]
        )),
    }
}

/// The placement setup for `G` in a drawable of `drawable` pixels with the window's insets in drawable pixels
/// (top, bottom, left, right, as the runner reads them), each clamped to the drawable; `phone` aligns a portrait
/// frame to the bottom (E5 rule 9).
pub fn screen_setup<G: Game>(
    drawable: [u32; 2],
    insets_tblr: [u32; 4],
    phone: bool,
) -> game::ScreenSetup {
    let [l, t, r, b] = crate::platform::screen_insets(insets_tblr);
    let [w, h] = drawable;
    game::ScreenSetup {
        screen: match G::ONE_BIT {
            Some(_) => crate::one_bit::screen(G::SCREEN),
            None => G::SCREEN,
        },
        insets: [l.min(w), t.min(h), r.min(w), b.min(h)],
        phone,
    }
}

fn play_configured<G: Game>(
    session: Session<G>,
    opts: PlayOptions,
    saves: Option<Box<dyn SaveHook<G>>>,
) -> anyhow::Result<Session<G>> {
    let services = crate::services::services_for::<G>(opts.services)?;
    let mut live = match opts.replay {
        Some(_) => LiveSession::playback(session),
        None => {
            let mut driver = opts.launch.filter(|_| G::LAUNCH_CONTEXT);
            crate::game_saves::list_saves_at_launch(driver.as_mut(), saves.as_deref());
            LiveSession::from_session(session, driver, crate::config::SNAPSHOT_EVERY)?
        }
    };
    live.set_services(services);
    let session = live.session();
    let mobile = cfg!(any(target_os = "ios", target_os = "android"));
    let platform = if mobile {
        Platform::touch_screen()
    } else {
        Platform::default()
    };
    let progress = opts.progress.map(|slots| {
        let (keeper, warning) = ProgressKeeper::for_run(
            slots,
            G::achievements(),
            G::score_tables(),
            opts.replay.is_some(),
        );
        if let Some(warning) = warning {
            eprintln!("achievements and scores: {warning}");
        }
        keeper
    });
    let layouts = crate::platform::data_dir(G::NAME)
        .map(|dir| Box::new(TouchFile::in_dir(&dir)) as Box<dyn TouchStore>);
    let mut touch = TouchDesk::for_game::<G>(opts.replay.is_none(), layouts);
    if mobile && !G::TOUCH.is_pointer() {
        touch.show();
    }
    let ctx = DrawCtx {
        platform,
        view: None,
        record: record(&progress),
        screen: None,
        window: None,
        services: live.service_text(),
        tick: session.tick_index(),
        touch: touch.controls(),
        cost: None,
        shapes_3d: crate::drawing::shapes_3d::<G>(),
    };
    let mut curr = DrawList::default();
    G::draw_with(session.state(), &ctx, &mut curr);
    let mut prev = DrawList::default();
    G::draw_with(session.state(), &ctx, &mut prev);
    let mut curr_3d = game::d3::DrawList3d::new();
    G::draw_3d_with(session.state(), &ctx, &mut curr_3d);
    let mut prev_3d = game::d3::DrawList3d::new();
    G::draw_3d_with(session.state(), &ctx, &mut prev_3d);
    let plans = Plans::new::<G>(session.state());
    #[cfg(feature = "audio")]
    let audio = opts.audio.map(|mut audio| {
        if let Some(settings) = G::audio_settings(session.state()) {
            apply_shell_settings(&mut audio, settings);
        }
        audio
    });
    #[cfg(target_os = "ios")]
    let (desktop, pads_used) = {
        let pads = ios_pads();
        let used = pads.used();
        let backend = crate::input::desktop::DesktopBackend::with_pads(pads);
        (SharedDesktop::new(backend), Some(used))
    };
    #[cfg(target_os = "android")]
    let (desktop, pads_used) = {
        let pads = android_pads();
        let used = pads.used();
        let backend = crate::input::desktop::DesktopBackend::with_pads(pads);
        (SharedDesktop::new(backend), Some(used))
    };
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
    let (desktop, pads_used) = {
        #[cfg(feature = "gamepad")]
        let backend = crate::input::desktop::DesktopBackend::with_gilrs();
        #[cfg(not(feature = "gamepad"))]
        let backend = crate::input::desktop::DesktopBackend::new();
        (SharedDesktop::new(backend), None)
    };
    #[cfg(target_arch = "wasm32")]
    let pads_used = None;
    let bindings = window_bindings::<G>(opts.bindings)?;
    let saves = saves.map(|mut hook| RunnerSaves {
        quick_allowed: hook.quick_keys() && crate::game_saves::quick_keys_free(&bindings),
        writer: SaveWriter::with_sync(hook.writer(), hook.sync_task()),
        hook,
        quick: None,
    });
    let map = runner_input_map(&bindings)?;
    let mut ui = opts.ui.unwrap_or_else(|| {
        ui::Host::new(
            ui::Theme::default(),
            None,
            ui::UiEnv::headless(),
            G::TICK_RATE,
        )
    });
    let controls = ui.env.controls;
    ui.env.prompts =
        ui::PromptTable::from_bindings(&controls, |bit, kind| input::prompt_label(&map, bit, kind));
    let mut input = RunnerInput::new(map, [1280, 720]);
    #[cfg(not(target_arch = "wasm32"))]
    input.add_adapter(desktop.clone());
    #[cfg(target_arch = "wasm32")]
    let _ = &mut input;
    #[cfg(feature = "audio")]
    let mut captions = audio
        .as_ref()
        .filter(|_| opts.captions)
        .map(|a| audio::captions::Captions::new(a.config()));
    #[cfg_attr(not(feature = "audio"), allow(unused_mut))]
    let mut audio_rules = Vec::new();
    #[cfg(feature = "audio")]
    if let Some(a) = audio.as_ref() {
        for (kind, sound) in &a.config().events {
            if let Some(politeness) = sound.announce {
                audio_rules.push(ui::a11y::AnnouncementSpec {
                    event: kind.clone(),
                    politeness,
                    key: sound.caption_key.clone().unwrap_or_default(),
                    key_left: None,
                    key_right: None,
                    fallback_text: sound.caption.clone(),
                    cooldown_ms: None,
                    range: None,
                    emit_caption: sound.caption.is_some() || sound.caption_key.is_some(),
                });
            }
        }
    }
    let (merged_rules, audio_owned) = crate::runner_ui::merge_announcements(
        &audio_rules,
        G::announcements(),
        &opts.announcements,
    );
    let announcer = ui::a11y::Announcer::new(merged_rules);
    #[cfg(feature = "audio")]
    if let (Some(caps), Some(a)) = (captions.as_mut(), audio.as_ref()) {
        let skip = a
            .config()
            .events
            .keys()
            .filter(|k| announcer.handles(k))
            .cloned()
            .collect();
        caps.skip_events(skip);
    }
    let mut runner = GameRunner {
        live,
        background_since: None,
        clock: TickClock::new(G::TICK_RATE),
        tick_period: Duration::from_nanos(1_000_000_000 / u64::from(G::TICK_RATE.max(1))),
        gfx: None,
        #[cfg(not(target_arch = "wasm32"))]
        desktop,
        input,
        pointer: match G::TOUCH {
            TouchMode::PointerAndPinch => TouchPointer::with_pinch(),
            TouchMode::Fingers => TouchPointer::with_fingers(),
            _ => TouchPointer::default(),
        },
        widget_touches: Vec::new(),
        touch,
        motion: MotionSampler::default(),
        #[cfg(target_os = "ios")]
        apple_motion: input::AppleMotion::default(),
        #[cfg(target_os = "android")]
        android_motion: None,
        face: input::FaceSampler::default(),
        #[cfg(target_os = "ios")]
        apple_face: input::AppleFace::default(),
        mouse_tilt: (G::MOTION && cfg!(debug_assertions) && !mobile && opts.replay.is_none())
            .then(MouseTilt::default),
        crank: (G::CRANK && !mobile && opts.replay.is_none()).then(input::CrankKeys::default),
        overlay: DrawList::default(),
        debug: DebugOverlay::for_game::<G>(opts.debug_overlay),
        meter: OverlayMeter::default(),
        profiler: Profiler::new(),
        recorder: ScopeRecorder::new(Arc::new(MonotonicClock::new())),
        console: DevConsole::for_game::<G>(),
        console_opened: false,
        #[cfg(feature = "audio")]
        captions,
        caption_buf: crate::captions::CaptionBuffer::default(),
        captions_on: opts.captions,
        announcer,
        audio_owned,
        #[cfg(all(feature = "screen-reader", not(target_arch = "wasm32")))]
        pending_a11y: Vec::new(),
        progress,
        toasts: Toasts::default(),
        suspended: false,
        platform,
        safe: [0.0; 4],
        insets: [0; 4],
        place: WindowPlace::default(),
        one_bit: crate::one_bit::Display::new::<G>(),
        resume_pending: false,
        #[cfg(target_os = "ios")]
        keyboard: crate::input::HidKeys::default(),
        #[cfg(all(target_os = "ios", feature = "audio"))]
        audio_policy: ios_audio_session(),
        #[cfg(all(target_os = "android", feature = "audio"))]
        audio_policy: audio::SessionPolicy::default(),
        pads_used,
        #[cfg(feature = "audio")]
        audio,
        video: (!G::videos().is_empty()).then(|| {
            crate::video::VideoHost::new(opts.videos.as_deref(), G::videos(), G::TICK_RATE)
        }),
        #[cfg(not(target_arch = "wasm32"))]
        videos_dir: opts.videos,
        stats: FrameStats::with_window(WINDOW),
        prev,
        curr,
        prev_3d,
        curr_3d,
        window_focused: true,
        cursor_locked: false,
        plans,
        last_frame: Instant::now(),
        frames: 0,
        exit_after_frames: opts.exit_after_frames,
        // A phone has no Escape to quit on; a game that owns Escape never quits on it (`Game::ESCAPE`).
        escape_quits: !mobile && escape_quits::<G>(),
        cost: CostMeter::for_game::<G>(opts.replay.is_some(), opts.speed_test.is_some()),
        replay: opts.replay,
        rewind: crate::rewind::AVAILABLE.then(crate::rewind::Rewind::new),
        watch_config: opts.watch_config,
        #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
        tools: tools::Tools::start(opts.tools.as_deref()),
        #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
        shader_watch: opts.shader_watch,
        #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
        asset_watch: opts.asset_watch,
        quality: opts.quality,
        #[cfg(not(target_arch = "wasm32"))]
        bug_reports: opts.bug_reports,
        ui: crate::runner_ui::RunnerUi::new(ui, [1280, 720]),
        saves,
        a11y: if opts.screen_reader {
            crate::a11y::Bridge::new()
        } else {
            crate::a11y::Bridge::new_disabled()
        },
        #[cfg(all(feature = "screen-reader", not(target_arch = "wasm32")))]
        a11y_proxy: None,
        speed: opts.speed_test.map(speed::Speed::new::<G>),
        limits: limits::Limits::new(),
        error: None,
    };
    #[cfg(target_os = "ios")]
    ios_scene_setup();
    #[cfg(target_os = "android")]
    let el = {
        use winit::platform::android::EventLoopBuilderExtAndroid;
        let app = android_native::app::take_android_app()
            .ok_or_else(|| anyhow::anyhow!("android_main did not provide an AndroidApp"))?;
        EventLoop::<RunnerEvent>::with_user_event()
            .with_android_app(app)
            .build()?
    };
    #[cfg(not(target_os = "android"))]
    let el = EventLoop::<RunnerEvent>::with_user_event().build()?;
    #[cfg(all(feature = "screen-reader", not(target_arch = "wasm32")))]
    {
        runner.a11y_proxy = Some(el.create_proxy());
    }
    el.set_control_flow(ControlFlow::Poll);
    el.run_app(&mut runner)?;
    runner
        .error
        .map_or_else(|| Ok(runner.live.into_session()), Err)
}

/// The record a runner's draws read: the keeper's, or none.
fn record(progress: &Option<ProgressKeeper<crate::saves::SaveSlots>>) -> &dyn Record {
    match progress {
        Some(keeper) => keeper.progress(),
        None => &NoRecord,
    }
}

/// Registers the UIKit scene delegate before the event loop starts (F-155).
#[cfg(target_os = "ios")]
fn ios_scene_setup() {
    ios_native::scene::register();
}

/// Sets up the iOS audio session and starts watching it (F-147).
#[cfg(all(target_os = "ios", feature = "audio"))]
fn ios_audio_session() -> audio::SessionPolicy {
    ios_native::audio_session::observe();
    ios_native::audio_session::configure();
    audio::SessionPolicy::default()
}

#[cfg(all(target_os = "ios", feature = "audio"))]
impl<G: Game> GameRunner<G> {
    /// Feeds `event` (a lifecycle change) or, with none, the session notes queued since the last frame through the
    /// session policy, and carries out what it says. Music follows other apps' audio from the start.
    fn audio_session(&mut self, event: Option<audio::SessionEvent>) {
        use audio::{RouteChange, SessionAction, SessionEvent};
        use ios_native::audio_session::{self as native, Note};
        let mut notes = Vec::new();
        native::drain(&mut notes);
        let mut events: Vec<SessionEvent> = notes
            .into_iter()
            .map(|note| match note {
                Note::InterruptionBegan => SessionEvent::InterruptionBegan,
                Note::InterruptionEnded => SessionEvent::InterruptionEnded,
                Note::RouteChanged(r) => {
                    SessionEvent::RouteChanged(RouteChange::from_apple_reason(r))
                }
                Note::MediaServicesReset => SessionEvent::MediaServicesReset,
                Note::OtherAudio(on) => SessionEvent::OtherAudio(on),
                Note::Configured(Err(e)) => {
                    eprintln!("audio session not configured: {e}");
                    SessionEvent::Configured
                }
                Note::Configured(Ok(())) => SessionEvent::Configured,
            })
            .collect();
        events.extend(event);
        if matches!(event, Some(SessionEvent::Foreground)) {
            native::check_other_audio();
        }
        for event in events {
            let Some(action) = self.audio_policy.handle(event) else {
                continue;
            };
            let Some(audio) = self.audio.as_mut() else {
                continue;
            };
            eprintln!("audio session: {event:?} -> {action:?}");
            let restarted = match action {
                SessionAction::SilenceMusic(on) => {
                    audio.silence_music(on);
                    Ok(())
                }
                SessionAction::Restart => audio.restart(),
                // The stream restarts when the policy sees `Configured`.
                SessionAction::Reconfigure => {
                    native::configure();
                    Ok(())
                }
            };
            if let Err(e) = restarted {
                eprintln!("audio did not restart: {e}");
            }
        }
    }
}

/// Game controllers through Apple's GameController framework, polled once a frame (F-145).
#[cfg(target_os = "ios")]
fn ios_pads() -> crate::input::desktop::SnapshotPads {
    use crate::input::desktop::{AppleGamepad, SnapshotPads};
    ios_native::pads::log_connections();
    let mut read = Vec::new();
    SnapshotPads::new(move |out| {
        read.clear();
        ios_native::pads::poll(&mut read);
        out.extend(read.iter().map(|p| {
            let pad = AppleGamepad {
                a: p.a,
                b: p.b,
                x: p.x,
                y: p.y,
                dpad: p.dpad,
                left_shoulder: p.left_shoulder,
                right_shoulder: p.right_shoulder,
                left_trigger: p.left_trigger,
                right_trigger: p.right_trigger,
                menu: p.menu,
                options: p.options,
                left_thumb: p.left_thumb,
                right_thumb: p.right_thumb,
                left_stick: p.left_stick,
                right_stick: p.right_stick,
            };
            (p.id, pad.snapshot())
        }));
    })
}

/// Polled game controllers on Android, fed from `MainActivity` through `android_native::pads`.
#[cfg(target_os = "android")]
fn android_pads() -> crate::input::desktop::SnapshotPads {
    use crate::input::desktop::{AppleGamepad, SnapshotPads};
    let mut read = Vec::new();
    SnapshotPads::new(move |out| {
        read.clear();
        android_native::pads::poll(&mut read);
        out.extend(read.iter().map(|p| {
            let bit = |n: u32| (p.buttons & (1 << n)) != 0;
            let pad = AppleGamepad {
                a: bit(0),
                b: bit(1),
                x: bit(2),
                y: bit(3),
                left_shoulder: bit(4),
                right_shoulder: bit(5),
                options: bit(6),
                menu: bit(7),
                dpad: [bit(8), bit(9), bit(10), bit(11)],
                left_thumb: bit(12),
                right_thumb: bit(13),
                left_stick: [p.axes[0], p.axes[1]],
                right_stick: [p.axes[2], p.axes[3]],
                left_trigger: p.axes[4],
                right_trigger: p.axes[5],
            };
            (p.id, pad.snapshot())
        }));
    })
}

#[cfg(all(target_os = "android", feature = "audio"))]
impl<G: Game> GameRunner<G> {
    /// Feeds lifecycle and Android audio focus / noisy-route events through `audio::SessionPolicy`.
    fn android_audio_session(&mut self, event: Option<audio::SessionEvent>) {
        use android_native::audio_session::{self as native, Note};
        use audio::{RouteChange, SessionAction, SessionEvent};
        let mut notes = Vec::new();
        native::drain(&mut notes);
        let mut events: Vec<SessionEvent> = notes
            .into_iter()
            .map(|note| match note {
                Note::InterruptionBegan => SessionEvent::InterruptionBegan,
                Note::InterruptionEnded => SessionEvent::InterruptionEnded,
                Note::RouteChanged => SessionEvent::RouteChanged(RouteChange::OldDeviceUnavailable),
                Note::SecondaryAudioStarted => SessionEvent::OtherAudio(true),
                Note::SecondaryAudioEnded => SessionEvent::OtherAudio(false),
            })
            .collect();
        events.extend(event);
        for event in events {
            let Some(action) = self.audio_policy.handle(event) else {
                continue;
            };
            let Some(audio) = self.audio.as_mut() else {
                continue;
            };
            android_native::app::log_info(&format!("audio session: {event:?} -> {action:?}"));
            let result = match action {
                SessionAction::SilenceMusic(on) => {
                    audio.silence_music(on);
                    Ok(())
                }
                SessionAction::Restart | SessionAction::Reconfigure => audio.restart(),
            };
            if let Err(err) = result {
                android_native::app::log_error(&format!("audio did not restart: {err}"));
            }
        }
    }
}

impl Default for PlayOptions {
    /// What [`play`] uses: no sounds, no saved progress and F9 bug reports in the engine's folder. A crate builds its options with
    /// `..PlayOptions::default()`, because another crate in the build may turn on a feature that adds a field here.
    fn default() -> PlayOptions {
        PlayOptions {
            exit_after_frames: None,
            bindings: ActionMap::default(),
            replay: None,
            watch_config: None,
            #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
            shader_watch: None,
            #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
            asset_watch: None,
            #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
            tools: None,
            quality: None,
            bug_reports: Some(crate::bug_report::DEFAULT_DIR.into()),
            debug_overlay: false,
            captions: false,
            screen_reader: true,
            announcements: Vec::new(),
            progress: None,
            #[cfg(feature = "audio")]
            audio: None,
            ui: None,
            launch: None,
            services: None,
            videos: None,
            speed_test: None,
        }
    }
}

/// Opens a window and plays `session` until Escape (unless the game owns it) or the window closes (or `exit_after_frames` frames, for checks).
pub fn play<G: Game>(session: Session<G>, exit_after_frames: Option<u32>) -> anyhow::Result<()> {
    play_with(
        session,
        PlayOptions {
            exit_after_frames,
            ..PlayOptions::default()
        },
    )
}
