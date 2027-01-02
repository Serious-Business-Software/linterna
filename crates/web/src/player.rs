//! The winit web event loop for one game: draws the game's draw list into the canvas.

use crate::dev_tools::WebDevTools;
use crate::gfx::init_gfx;
use crate::input::{
    WebGamepads, WebInput, cursor_event, key, key_event, mouse_button_event, wheel_event,
};
use crate::launch::{BrowserClock, WebProfile};
use crate::lifecycle::{TabLifecycle, VisibilityListener};
use crate::playing::{self, Playing};
use crate::progress::WebProgress;
use crate::services::EntryServices;
use crate::settings::LocalStorage;
use crate::text::{FieldFocus, FieldListeners, FieldQueue, FocusMove};
use crate::touch::CanvasTouch;
use crate::touch_controls::{Finger, PageTouchLayout, WebTouchControls};
use audio::{AudioBackend, AudioPlayer};
use game::d3::{DrawList3d, PointerMode3d};
use game::platform::{InputKind, Platform, TouchMode};
use game::progress::{DrawCtx, Record};
use game::render::Detail;
use game::touch_controls::{ADJUST_TOUCH, TouchControls};
use game::{DrawList, Game, Inputs};
use render::plan::{listener_camera_in, pointer_camera};
use runtime::bindings::ActionMap;
use runtime::clock::TickClock;
use runtime::config::{Common, SNAPSHOT_EVERY, load_config, session_at};
use runtime::game_runner::{apply_shell_settings, frame_tick_budget};
use runtime::gfx::Gfx;
use runtime::input::{
    DefaultResolver, DeviceEvent, HostEvent, InputBackend, LiveInput, MotionSampler, TouchPhase,
};
use runtime::launch::{LaunchDriver, LiveSession, SeedPolicy};
use runtime::overlay::OverlayMeter;
use runtime::plans::Plans;
use runtime::progress::ProgressKeeper;
use runtime::runner_ui::{RunnerUi, merge_announcements};
use runtime::toast::Toasts;
use runtime::window::{WindowChange, WindowPlace};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_time::Instant;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, WindowEvent};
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
    editing: bool,
    /// A moment's verdict while one plays (`"valid"` or `"invalid"`).
    verdict: Option<&'static str>,
}

thread_local! {
    /// The moment `start_moment` asked for: its fragment and the fetched file's text, taken by `run`.
    static MOMENT: RefCell<Option<(String, Option<String>)>> = const { RefCell::new(None) };
    static STATUS: RefCell<Status> = RefCell::new(Status::default());
    static BINDINGS: RefCell<(u64, ActionMap)> = RefCell::new((0, ActionMap::default()));
    static RUNNING_GAME: RefCell<Option<String>> = const { RefCell::new(None) };
    static RESTART: RefCell<Option<Vec<String>>> = const { RefCell::new(None) };
    /// The launch entry `start_at_entry` asked for, by name, taken by `run`.
    static ENTRY: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// [`start`] with the first session at the launch entry `entry` names (checked against the game's entries).
pub fn start_at_entry(
    canvas_id: &str,
    game: &str,
    seed: u32,
    sets: Vec<String>,
    entry: &str,
) -> anyhow::Result<()> {
    ENTRY.with(|e| *e.borrow_mut() = Some(entry.to_string()));
    let started = start(canvas_id, game, seed, sets);
    ENTRY.with(|e| e.borrow_mut().take());
    started
}

/// Validates restart overrides against the running game and queues them for the next frame.
pub fn restart(sets: Vec<String>) -> anyhow::Result<()> {
    let game = RUNNING_GAME
        .with(|game| game.borrow().clone())
        .ok_or_else(|| anyhow::anyhow!("no game is running"))?;
    crate::restart_overrides(&game, &sets).map_err(|e| anyhow::anyhow!(e))?;
    RESTART.with(|pending| *pending.borrow_mut() = Some(sets));
    Ok(())
}

fn take_restart() -> Option<Vec<String>> {
    RESTART.with(|pending| pending.borrow_mut().take())
}

pub fn set_bindings(map: ActionMap) {
    BINDINGS.with(|b| {
        let mut slot = b.borrow_mut();
        slot.0 = slot.0.wrapping_add(1);
        slot.1 = map;
    });
}

pub fn status() -> String {
    STATUS.with(|s| {
        let s = s.borrow();
        let base = crate::status_json_with_sleep(
            s.tick,
            &s.hash,
            s.checkpoint.as_deref(),
            s.ended,
            s.sleeping,
        );
        let base = crate::status_with_editing(&base, s.editing);
        crate::moment::status_with_moment(&base, crate::paused(), s.verdict)
    })
}

/// Plays the moment `fragment` names, paused at its tick (`file_text` is the fetched run of a `file` link).
pub fn start_moment(
    canvas_id: &str,
    game: &str,
    fragment: &str,
    file_text: Option<String>,
) -> anyhow::Result<()> {
    MOMENT.with(|m| *m.borrow_mut() = Some((fragment.to_string(), file_text)));
    crate::set_paused(true);
    let started = start(canvas_id, game, 0, Vec::new());
    MOMENT.with(|m| m.borrow_mut().take());
    started
}

/// Shows the fallback message when the page has an element with this id.
const FALLBACK_ID: &str = "fallback";
/// Frames the page's insets are read again after a resize or a turn.
const SETTLING: u8 = 60;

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
pub(crate) struct GestureUnlockGuard {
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

/// The session type the player steps: launch games keep their profile in `localStorage` (E4).
type Live<G> = LiveSession<G, WebProfile<LocalStorage>, BrowserClock>;

struct Player<G: Game> {
    canvas: web_sys::HtmlCanvasElement,
    /// The session, stepped and replaced only through `LiveSession` (E4 rule 17).
    live: Live<G>,
    /// When the page lost focus or was hidden, for E4's restart after a long background.
    background_since: Option<Instant>,
    tab: TabLifecycle,
    _visibility: VisibilityListener,
    gfx: Rc<RefCell<Option<Gfx>>>,
    started: bool,
    /// See `crate::attended`.
    attended: bool,
    focused: bool,
    clock: TickClock,
    input: LiveInput,
    host: WebInput,
    gamepads: Option<WebGamepads>,
    touch: Option<CanvasTouch>,
    /// The on-screen touch controls, which press keys (TC-11).
    controls: WebTouchControls,
    motion: MotionSampler,
    /// The page's motion events: only for a game with `Game::MOTION` that is being played, not a moment.
    motion_sensor: Option<crate::motion::MotionSensor>,
    /// The page's text field, focused while the game edits text.
    text: Option<FieldListeners>,
    text_focus: FieldFocus,
    text_queue: FieldQueue,
    use_shell_bindings: bool,
    bindings_rev: u64,
    audio: Option<AudioPlayer<Box<dyn AudioBackend>>>,
    _audio_unlock: Option<GestureUnlockGuard>,
    /// The game's clips, when it has any.
    video: Option<crate::video::VideoPlayback>,
    ends: crate::EndHistory,
    /// The tick whose hash `status` keeps as the checkpoint.
    checkpoint: u32,
    /// The built-in default config a restart re-initialises from (with the running session's seed).
    default_config: &'static str,
    last_frame: Instant,
    prev: DrawList,
    curr: DrawList,
    prev_3d: DrawList3d,
    curr_3d: DrawList3d,
    look_touch: Option<(u64, [f32; 2])>,
    plans: Plans,
    /// Debug overlay (F3), profiler view (F4), and developer console (Backquote), plus overlay meter and draw list.
    dev: WebDevTools,
    meter: OverlayMeter,
    /// What frames cost, for a game that asks. The browser's graphics time is not measured.
    cost: Option<runtime::frame_cost::CostMeter>,
    overlay: DrawList,
    /// Sound captions, kept while `crate::captions_on()` (QW-4); none without audio.
    captions: Option<audio::captions::Captions>,
    caption_buf: runtime::captions::CaptionBuffer,
    announcer: ui::a11y::Announcer,
    audio_owned: std::collections::BTreeSet<String>,
    a11y: crate::a11y_dom::DomMirror,
    a11y_was_on: bool,
    /// The game's achievements and high scores in `localStorage`, and toasts for new unlocks.
    progress: ProgressKeeper<WebProgress<LocalStorage>>,
    toasts: Toasts,
    /// The game's widgets, resolved and drawn as the desktop window does (UI contract, Fixed rules 10 and 17).
    ui: RunnerUi,
    /// Live input, or a moment's recording played back.
    moment: crate::moment::MomentPlay,
    /// F6 rewind and branch, in development builds only (`rewind::AVAILABLE`, the `rewind` feature here).
    rewind: Option<runtime::rewind::Rewind<G>>,
    /// The page's safe-area insets in drawable pixels (left, top, right, bottom) and whether it is a phone, read
    /// again after a resize or a turn (E5 rule 9).
    insets: Option<([u32; 4], bool)>,
    /// How the screen was turned when they were read, and for how many more frames they are read again.
    angle: Option<i32>,
    settling: u8,
    /// The window as the game's screen was last placed in it.
    place: WindowPlace,
    /// The device and its window as the game sees them.
    platform: Platform,
    /// The game's save slots in `localStorage`, for a game registered with saves (`GameEntry::with_saves`).
    saves: Option<crate::saves::PageSaves<G>>,
}

impl<G: Game> Player<G> {
    /// Moves polled pads, canvas touches, the touch controls' keys and text field reports into the ordered host queue.
    /// While `adjusting`, fingers still reach the screen that adjusts the controls. Returns whether the player touched.
    fn collect_devices(&mut self, suppress_controls: bool, adjusting: bool) -> bool {
        let mut touched = false;
        if let Some(gamepads) = self.gamepads.as_mut() {
            let mut events = Vec::new();
            gamepads.drain(&mut events);
            for event in events {
                self.host.push(event);
            }
        }
        let mut events = Vec::new();
        if let Some(touch) = self.touch.as_ref() {
            // No tick takes the fingers of a paused page, and what was tapped then must not play afterwards.
            let paused = G::TOUCH == TouchMode::Fingers && crate::paused();
            if (suppress_controls && !adjusting) || paused {
                touch.cancel();
                self.look_touch = None;
            }
            touched = touch.touched();
            touch.drain(&mut events);
        }
        let state = self.live.session().state();
        let look_mode = G::pointer_3d(state) == Some(PointerMode3d::LockedLook);
        for event in events {
            if let HostEvent::Device(DeviceEvent::Touch { id, phase, px }) = event {
                let on_widget = |px| self.ui.takes_touch::<G>(state, px);
                let finger = self.controls.contact((id, phase, px), look_mode, on_widget);
                if suppress_controls || finger == Finger::Adjusting {
                    continue;
                }
                if look_mode && finger == Finger::Game {
                    match phase {
                        TouchPhase::Start if self.look_touch.is_none() => {
                            self.look_touch = Some((id, px));
                        }
                        TouchPhase::Move => {
                            if let Some((tid, prev)) = &mut self.look_touch
                                && *tid == id
                            {
                                self.host.device(DeviceEvent::RawMouseDelta([
                                    px[0] - prev[0],
                                    px[1] - prev[1],
                                ]));
                                *prev = px;
                            }
                        }
                        TouchPhase::End | TouchPhase::Cancel
                            if self.look_touch.is_some_and(|(tid, _)| tid == id) =>
                        {
                            self.look_touch = None;
                        }
                        _ => {}
                    }
                }
            }
            if !suppress_controls {
                self.host.push(event);
            }
        }
        if suppress_controls {
            self.controls.release_all();
        }
        let mut keys = Vec::new();
        self.controls.drain(&mut keys);
        for key in keys {
            self.host.device(key);
        }
        let mut text = self.text_queue.borrow_mut();
        let skip_hidden_text =
            suppress_controls || crate::screen_reader_on() || self.a11y.is_focused();
        for event in text.drain(..) {
            if skip_hidden_text && matches!(event, runtime::input::HostEvent::Text(_)) {
                continue;
            }
            self.host.push(event);
        }
        touched
    }

    /// Reads the page's motion events for a frame: none in the background, no turning while input is `dropped`.
    fn read_motion(&mut self, dropped: bool) {
        let Some(sensor) = self.motion_sensor.as_ref() else {
            return;
        };
        if self.background_since.is_some() {
            sensor.rest();
            self.motion.stop();
            return;
        }
        sensor.read(&mut self.motion);
        if dropped {
            self.motion.drop_turning();
        }
    }

    /// The page's insets and whether it is on a phone. They are read again for a while after a resize or a turn of the
    /// screen, because a half turn resizes nothing and a browser may say the new ones some frames late.
    fn page_insets(&mut self) -> ([u32; 4], bool) {
        let angle = crate::motion::screen_angle();
        if angle != self.angle {
            (self.angle, self.settling) = (angle, SETTLING);
        }
        match self.insets {
            Some(known) if self.settling == 0 => known,
            _ => {
                self.settling = self.settling.saturating_sub(1);
                *self.insets.insert(read_insets())
            }
        }
    }

    /// Takes in the window as it is now: the only path for a resize, insets and a turn (resize and fold contract, rule
    /// 4). The composer, the input, the touch controls and the UI get the game's screen as it is placed, the fingers
    /// let go if it moved under them, and the state is drawn again without a tick. Call it before input is read.
    fn follow_window(&mut self) {
        let Some(size) = self.gfx.borrow().as_ref().map(|g| g.size) else {
            return;
        };
        let (insets, phone) = self.page_insets();
        let setup = game::ScreenSetup {
            screen: G::SCREEN,
            insets,
            phone,
        };
        let change = self.place.update(setup, size, None);
        if change == WindowChange::None {
            return;
        }
        if let Some(g) = self.gfx.borrow_mut().as_mut() {
            g.composer.set_screen(setup);
        }
        self.input.set_screen(setup);
        self.ui.set_viewport(size);
        self.ui.set_screen(setup);
        self.controls.desk.set_viewport(size);
        self.controls.desk.set_screen(setup);
        self.controls.on_device(phone, &mut self.platform);
        self.platform.safe_area = self.place.safe_area();
        if change == WindowChange::Moved {
            if let Some(touch) = self.touch.as_ref() {
                touch.let_go();
            }
            self.controls.let_go();
            self.look_touch = None;
            self.motion.drop_turning();
        }
        self.redraw_in_place();
    }

    /// Replaces the session with a fresh one from the default config and overrides: a launch game relaunches
    /// with its latest profile (E4 rule 17).
    fn restart(&mut self, sets: Vec<String>) {
        let common = Common {
            sets,
            ..Common::default()
        };
        let replaced = load_config::<G>(self.default_config, &common)
            .and_then(|config| Ok(self.live.replace_config(config)?));
        match replaced {
            Ok(()) => {
                self.tab.discard_resume();
                self.live.take_cycled();
                self.reset_session_state();
            }
            Err(e) => show_fallback(&format!("restart failed: {e:#}")),
        }
    }

    /// Resets what belongs to a session after a new one started (E4 rule 16): both draw lists, the render plans,
    /// the end watch, the tick clock's leftover time, the UI's focus and text editing, and the status `status()`
    /// reports (tick 0, the new hash, no checkpoint or end yet).
    fn reset_session_state(&mut self) {
        self.dev.clear_profiler();
        self.prev.clear();
        self.curr.clear();
        let (record, on) = (
            self.progress.progress(),
            (
                self.platform,
                self.place.view(),
                self.live.service_text(),
                self.controls.desk.controls(),
                runtime::frame_cost::lent(&self.cost, &self.rewind),
            ),
        );
        let tick = self.live.session().tick_index();
        draw::<G>(
            self.live.session().state(),
            record,
            on,
            tick,
            &mut self.prev,
        );
        draw::<G>(
            self.live.session().state(),
            record,
            on,
            tick,
            &mut self.curr,
        );
        self.prev_3d.clear();
        self.curr_3d.clear();
        draw_3d::<G>(
            self.live.session().state(),
            record,
            on,
            tick,
            &mut self.prev_3d,
        );
        draw_3d::<G>(
            self.live.session().state(),
            record,
            on,
            tick,
            &mut self.curr_3d,
        );
        self.look_touch = None;
        self.motion.drop_turning();
        self.plans = Plans::new::<G>(self.live.session().state());
        if let Some(video) = self.video.as_mut() {
            video.restart(self.audio.as_mut(), self.captions.as_mut());
        }
        self.ends = crate::EndHistory::default();
        if let Some(rewind) = self.rewind.as_mut() {
            rewind.close();
        }
        self.clock = TickClock::new(G::TICK_RATE);
        self.announcer.clear();
        self.last_frame = Instant::now();
        if let Some(capture) = self.ui.new_session() {
            self.host.push(runtime::input::HostEvent::Capture(capture));
        }
        let (hash, sleeping) = (
            self.live.session().hash().to_hex(),
            G::tick_scale(self.live.session().state()) > 1,
        );
        STATUS.with(|s| {
            *s.borrow_mut() = Status {
                tick: 0,
                hash,
                checkpoint: None,
                ended: None,
                sleeping,
                editing: false,
                verdict: self.moment.verdict(),
            }
        });
    }

    /// Draws the state into both draw lists again without a tick, so nothing moves on the way: the touch controls or
    /// the screen's place changed.
    fn redraw_in_place(&mut self) {
        let (record, on) = (
            self.progress.progress(),
            (
                self.platform,
                self.place.view(),
                self.live.service_text(),
                self.controls.desk.controls(),
                runtime::frame_cost::lent(&self.cost, &self.rewind),
            ),
        );
        let state = self.live.session().state();
        let tick = self.live.session().tick_index();
        for out in [&mut self.prev, &mut self.curr] {
            out.clear();
            draw::<G>(state, record, on, tick, out);
        }
        for out in [&mut self.prev_3d, &mut self.curr_3d] {
            out.clear();
            draw_3d::<G>(state, record, on, tick, out);
        }
    }

    /// Draws the session where a rewind key left it (no interpolation from the tick before), and reports its tick, hash
    /// and the end as it stood at that tick.
    fn show_rewound(&mut self) {
        self.redraw_in_place();
        self.plans = Plans::new::<G>(self.live.session().state());
        let (tick, hash) = (self.live.session().tick_index(), self.live.session().hash());
        self.ends.at(tick);
        STATUS.with(|s| {
            let mut s = s.borrow_mut();
            (s.tick, s.hash, s.ended) = (tick, hash.to_hex(), self.ends.ended());
        });
    }

    fn wants_pointer_lock(&self) -> bool {
        let scrubbing = self.rewind.as_ref().is_some_and(|r| r.is_scrubbing());
        !self.moment.is_playback()
            && !self.tab.hidden()
            && self.focused
            && !self.dev.console.is_open()
            && !scrubbing
            && !self.ui.shows()
            && G::pointer_3d(self.live.session().state()) == Some(PointerMode3d::LockedLook)
    }

    fn canvas_pointer_locked(&self) -> bool {
        web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.pointer_lock_element())
            .is_some_and(|el| {
                let canvas_el: &web_sys::Element = self.canvas.as_ref();
                &el == canvas_el
            })
    }

    fn sync_pointer_lock(&mut self) {
        let mode = G::pointer_3d(self.live.session().state());
        let locked = self.wants_pointer_lock()
            && (self.canvas_pointer_locked() || self.look_touch.is_some());
        self.input.set_pointer_mode(mode, locked);
        if !self.wants_pointer_lock()
            && self.canvas_pointer_locked()
            && let Some(doc) = web_sys::window().and_then(|w| w.document())
        {
            doc.exit_pointer_lock();
        }
    }

    /// Plays the rumbles and the haptic the last tick asked for, on a pad or on the phone.
    fn send_haptics(&mut self) {
        let (input, gamepads) = (&self.input, &mut self.gamepads);
        runtime::input::play_haptics(
            self.live.session().events(),
            |player, effect| match (input.pad_for_player(player), gamepads.as_mut()) {
                (Some(pad), Some(gamepads)) => gamepads.rumble(pad, effect),
                _ => Err(runtime::input::RumbleError::Disconnected),
            },
            crate::haptics::play,
        );
    }

    /// Starts the pending new session, if any, before a tick's inputs are built.
    fn begin_tick(&mut self) {
        self.live.begin_tick();
        if self.live.take_cycled() {
            self.reset_session_state();
        }
    }

    /// Whether the canvas has the page's focus, or what stands in for it: the text field or the screen-reader mirror.
    fn has_focus(&self) -> bool {
        let in_field = self.text.as_ref().is_some_and(|text| text.is_focused());
        self.focused || in_field || self.a11y.is_focused()
    }

    /// Moves the page's focus to the text field while the game edits text and back to the canvas after. The
    /// screen-reader mirror has fields of its own.
    fn follow_editing(&mut self) {
        let editing = self.ui.host().editing();
        STATUS.with(|s| s.borrow_mut().editing = editing);
        let Some(text) = self.text.as_ref().filter(|_| !crate::screen_reader_on()) else {
            return;
        };
        text.set_areas(self.ui.text_areas::<G>(self.live.session().state()));
        match self.text_focus.step(text.focus_at(self.focused), editing) {
            Some(FocusMove::ToField) => text.take_focus(),
            Some(FocusMove::ToCanvas) => text.give_focus(),
            Some(FocusMove::Submit) => {
                for down in [true, false] {
                    let enter = DeviceEvent::Key(runtime::input::KeyCode::Enter, down);
                    self.host.device(enter);
                }
                text.give_focus();
            }
            Some(FocusMove::Leave) => {
                self.background(true);
                self.host.focus(false);
            }
            Some(FocusMove::Back) => {
                self.background(false);
                self.host.focus(true);
            }
            None => {}
        }
    }

    /// Whether the player is playing; `waits` when time stands still because the canvas has no focus.
    fn playing(&mut self, waits: bool) -> Playing {
        let stopped = crate::paused()
            || self.moment.is_playback()
            || self.controls.desk.holds_off()
            || self.ends.ended().is_some()
            || !G::in_play(self.live.session().state());
        Playing::now(waits, stopped)
    }

    /// The page lost focus or was hidden (`true`), or is back (`false`): E4 rule 12's background.
    fn background(&mut self, away: bool) {
        if away {
            // A hidden page gets no more frames, so it is said here.
            if self.attended {
                playing::tell(self.playing(true));
            }
            // Every finger lifts when the page is hidden (M-31), or a key a touch control holds would stay down.
            if let Some(touch) = self.touch.as_ref() {
                touch.cancel();
            }
            self.controls.leave();
            self.live.backgrounded();
            self.background_since.get_or_insert_with(Instant::now);
        } else if !self.tab.hidden()
            && let Some(since) = self.background_since.take()
        {
            if let Some(sensor) = self.motion_sensor.as_ref() {
                sensor.rest();
            }
            self.live.foregrounded(since.elapsed().as_secs());
        }
    }

    fn visibility_changed(&mut self, hidden: bool) {
        // The Shell treats BACKGROUNDED like Back, so sending it over a menu can resume play.
        let shell_playing = !self.use_shell_bindings || G::in_play(self.live.session().state());
        let record = shell_playing
            && !self.moment.is_playback()
            && !crate::paused()
            && !self.rewind.as_ref().is_some_and(|r| r.is_scrubbing())
            && self.gfx.borrow().is_some()
            && self.live.session().tick_index() > 0;
        let Some(inputs) = self.tab.visibility_changed(hidden, record) else {
            return;
        };
        self.last_frame = Instant::now();
        self.clock = TickClock::new(G::TICK_RATE);
        self.background(hidden);
        if hidden {
            self.host.focus(false);
            self.look_touch = None;
            self.motion.drop_turning();
            self.sync_pointer_lock();
            for input in inputs.into_iter().flatten() {
                self.frame(Some(input));
            }
        } else {
            // The active DOM element can retain focus across a visibility change.
            self.host.focus(self.has_focus());
            if let Some(gamepads) = self.gamepads.as_mut() {
                gamepads.resync_pads();
            }
            if let Some(g) = self.gfx.borrow().as_ref() {
                g.window.request_redraw();
            }
        }
    }

    /// Acts on the save and load requests among `events` and on a quick-save key, toasting each outcome; a load
    /// resets what belongs to a session, as a new session does, and applies its audio settings.
    fn run_saves(&mut self, events: &[game::Event], quick: Option<runtime::game_saves::QuickKey>) {
        let Some(saves) = self.saves.as_mut() else {
            return;
        };
        let now = web_time::SystemTime::now()
            .duration_since(web_time::UNIX_EPOCH)
            .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
        let outcomes = saves.act(&mut self.live, events, quick, now);
        for (action, outcome) in outcomes {
            let loaded =
                matches!(action, runtime::game_saves::SaveAction::Load(_)) && outcome.is_ok();
            let [title, line] = runtime::game_saves::toast_lines(action, outcome.as_ref());
            self.toasts.push_message(title, line);
            if loaded {
                self.tab.discard_resume();
                self.live.take_cycled();
                self.reset_session_state();
                let tick = self.live.session().tick_index();
                STATUS.with(|s| s.borrow_mut().tick = tick);
                if let (Some(audio), Some(settings)) = (
                    self.audio.as_mut(),
                    G::audio_settings(self.live.session().state()),
                ) {
                    apply_shell_settings(audio, settings);
                }
            }
        }
    }

    /// Runs the ticks that are due, draws one interpolated frame, and asks for the next animation frame.
    fn frame(&mut self, transition: Option<Inputs>) {
        if transition.is_none() && self.tab.hidden() {
            return;
        }
        if transition.is_none()
            && let Some(sets) = take_restart()
        {
            self.restart(sets);
        }
        BINDINGS.with(|b| {
            let slot = b.borrow();
            if slot.0 != self.bindings_rev {
                let map = crate::game_live_bindings::<G>(&slot.1, self.use_shell_bindings)
                    .unwrap_or_else(|_| {
                        crate::game_live_bindings::<G>(&ActionMap::default(), false)
                            .expect("built-in bindings import")
                    });
                self.input.set_map(map);
                if let Some(saves) = self.saves.as_mut() {
                    saves.rebind(&slot.1);
                }
                self.bindings_rev = slot.0;
            }
        });
        if transition.is_none() && crate::take_link_request() {
            crate::offer_moment_link(self.moment.link(self.live.session()));
        }
        let scrubbing = self.rewind.as_ref().is_some_and(|r| r.is_scrubbing());
        let now = Instant::now();
        let elapsed = now.duration_since(self.last_frame);
        self.last_frame = now;
        let wall_ns = u64::try_from(elapsed.as_nanos()).unwrap_or(u64::MAX);
        self.follow_window();
        if transition.is_none() {
            self.follow_editing();
        }
        let size = self.place.size().unwrap_or([1280, 720]);
        self.controls.desk.advance(wall_ns);
        let adjusting = self.controls.desk.holds_off();
        let suppress = self.dev.take_clear_keys() || scrubbing || transition.is_some();
        let clear_inputs = suppress || adjusting;
        let touched = self.collect_devices(clear_inputs, adjusting && !suppress);
        self.sync_pointer_lock();
        let mut events = Vec::new();
        self.host.drain(&mut events);
        self.input.ingest(&events);
        let used = events.iter().rev().find_map(|event| match event {
            HostEvent::Device(device) => runtime::platform::input_kind(device),
            _ => None,
        });
        if clear_inputs {
            self.input.clear_controls();
            // Pads report axes only when they change: re-read them so a stick held through the console counts.
            if let Some(gamepads) = self.gamepads.as_mut() {
                gamepads.resync_pads();
            }
        }
        // The touch controls' keys mean the player touched.
        if let Some(kind) = used.filter(|_| !clear_inputs) {
            let kind = if touched { InputKind::Touch } else { kind };
            if kind == InputKind::Controller {
                self.controls.desk.hide();
            }
            self.platform.last_input = kind;
        }
        self.ui.host_mut().env.last_input = self.platform.last_input;
        self.ui.ingest(&events, size);
        if clear_inputs {
            self.ui.clear_pointer();
        }
        for problem in self.controls.desk.take_problems() {
            web_sys::console::warn_1(&format!("touch controls: {problem}").into());
        }
        if self.controls.desk.take_changed() {
            self.redraw_in_place();
        }
        self.announcer
            .advance(u32::try_from(wall_ns / 1_000_000).unwrap_or(u32::MAX));
        self.caption_buf.advance(wall_ns);
        let ns = if !self.tab.hidden()
            && crate::runs(self.attended, self.has_focus())
            && !crate::paused()
        {
            wall_ns
        } else {
            0
        };
        self.read_motion(clear_inputs || ns == 0 || self.dev.console.is_open());
        if let Some(captions) = self.captions.as_mut() {
            match crate::captions_on() {
                true => captions.advance(ns),
                false => captions.clear(),
            }
        }
        if !crate::captions_on() {
            self.caption_buf = runtime::captions::CaptionBuffer::default();
        }
        self.drain_a11y_events(scrubbing);
        let (ticks, frac) = self
            .clock
            .advance(ns.min(Duration::from_secs(1).as_nanos() as u64));
        let scale = G::tick_scale(self.live.session().state()).max(1);
        let ticks = self.rewind.as_ref().map_or(ticks, |r| r.frame_ticks(ticks));
        // Nothing ticks while the player adjusts the touch controls.
        let (ticks, frac) = if adjusting { (0, 1.0) } else { (ticks, frac) };
        let mut ran = 0u32;
        let budget = if transition.is_some() {
            1
        } else {
            frame_tick_budget(ticks, scale)
        };
        for _ in 0..budget {
            self.begin_tick();
            self.sync_pointer_lock();
            let state = self.live.session().state();
            let (plan, view) = (&self.plans.curr, G::view(state));
            let (camera, listener) = (
                pointer_camera(plan, &view, size),
                listener_camera_in(plan, &view, size, [0.0; 4]),
            );
            let listener_3d = self
                .curr_3d
                .cameras()
                .last()
                .map(|c| (c.eye, c.orientation));
            let (inputs, cues) = if let Some(inputs) = transition {
                (inputs, Vec::new())
            } else {
                let mut inputs =
                    self.input
                        .sample(&DefaultResolver, &camera, G::mouse_space(state));
                inputs.motion = self.motion.take();
                let cues = self.ui.tick_live(&mut self.live, &mut inputs);
                if let Some(touch) = self.touch.as_ref() {
                    inputs.fingers = touch.fingers(&self.ui);
                }
                self.tab.resume_on_tick(&mut inputs);
                (inputs, cues)
            };
            let tick = self.live.session().tick_index();
            let Some(inputs) = self.moment.input(tick, inputs) else {
                break;
            };
            if let Some(audio) = self.audio.as_mut() {
                let started = Instant::now();
                let theme = self.ui.host().theme();
                ui::play_cues(theme, &cues, &mut runtime::ui_feed::AudioCues(audio));
                self.meter.audio(nanos_since(started));
            }
            let settings = G::audio_settings(self.live.session().state());
            self.dev.recorder.reset();
            let started = Instant::now();
            let tick_tok = self.dev.recorder.enter("tick");
            if transition.is_some()
                && inputs.lifecycle() == Some(game::platform::Lifecycle::Backgrounded)
            {
                self.tab.background_recorded();
            }
            self.live.step_profiled(&inputs, &mut self.dev.recorder);
            if let Some(rewind) = self.rewind.as_mut() {
                rewind.after_step();
            }
            self.dev.recorder.exit(tick_tok);
            let tick_ns = nanos_since(started);
            self.meter.tick(tick_ns);
            for warning in self.live.take_warnings() {
                web_sys::console::warn_1(&format!("profile: {warning}").into());
            }
            for problem in self.live.take_service_problems() {
                web_sys::console::warn_1(&problem.into());
            }
            ran += 1;
            let tick = self.live.session().tick_index();
            self.ends
                .after_step(&inputs, self.live.session().events(), tick);
            if let Some(video) = self.video.as_mut() {
                video.step(
                    self.live.session().events(),
                    tick,
                    self.audio.as_mut(),
                    runtime::captions::video_target::<G>(
                        self.captions.as_mut(),
                        self.live.session().state(),
                    ),
                );
            }
            if !self.moment.is_playback() {
                self.send_haptics();
            }
            if self.moment.is_playback() {
                // A recording never writes the player's achievements or scores.
            } else {
                let events = self.live.session().events();
                if events.iter().any(|e| e.kind == ADJUST_TOUCH) {
                    self.controls.desk.request();
                }
                if let Err(e) = self.progress.after_tick(events) {
                    web_sys::console::error_1(
                        &format!("achievements and scores not saved: {e}").into(),
                    );
                }
            }
            self.toasts
                .push_unlocked::<G>(self.progress.take_unlocked());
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
                if let Some(captions) = self.captions.as_mut().filter(|_| crate::captions_on()) {
                    let strings = self.ui.strings();
                    captions.hear_3d_with(
                        self.live.session().events(),
                        self.live.session().event_positions(),
                        self.live.session().event_positions_3d(),
                        listener.center,
                        listener.half_extent_units[0],
                        listener_3d,
                        |k, ev| strings.optional_event(k, ev),
                    );
                    let errs = strings.errors();
                    drop(strings);
                    self.ui.log_string_errors(errs);
                }
                self.meter.audio(nanos_since(started));
            }
            self.observe_announcements(&listener, listener_3d);
            let started = Instant::now();
            std::mem::swap(&mut self.prev, &mut self.curr);
            self.curr.clear();
            let draw_tok = self.dev.recorder.enter("draw");
            let state = self.live.session().state();
            let record = self.progress.progress();
            let touch = self.controls.desk.controls();
            let on = (
                self.platform,
                self.place.view(),
                self.live.service_text(),
                touch,
                runtime::frame_cost::lent(&self.cost, &self.rewind),
            );
            let tick = self.live.session().tick_index();
            self.curr.with_profiler(&mut self.dev.recorder, |out| {
                draw::<G>(state, record, on, tick, out)
            });
            std::mem::swap(&mut self.prev_3d, &mut self.curr_3d);
            self.curr_3d.clear();
            draw_3d::<G>(state, record, on, tick, &mut self.curr_3d);
            self.dev.recorder.exit(draw_tok);
            self.plans.advance::<G>(self.live.session().state());
            let draw_ns = nanos_since(started);
            self.meter.draw(draw_ns);
            self.dev.profiler.record_from(
                self.live.session().tick_index(),
                tick_ns.saturating_add(draw_ns),
                &mut self.dev.recorder,
            );
            if self.saves.is_some() && !self.moment.is_playback() {
                let events = self.live.session().events().to_vec();
                self.run_saves(&events, None);
            }
            if self.live.session().tick_index() == self.checkpoint {
                let hash = self.live.session().hash().to_hex();
                STATUS.with(|s| s.borrow_mut().checkpoint = Some(hash));
            }
            if self.controls.desk.is_adjusting() {
                break;
            }
            if scale > 1 && G::tick_scale(self.live.session().state()) <= 1 {
                break;
            }
        }
        if transition.is_none() {
            let quick = self.saves.as_mut().and_then(|s| s.take_quick());
            self.run_saves(&[], quick);
        }
        if ran > 0 {
            let (tick, hash) = (
                self.live.session().tick_index(),
                self.live.session().hash().to_hex(),
            );
            let sleeping = G::tick_scale(self.live.session().state()) > 1;
            STATUS.with(|s| {
                let mut s = s.borrow_mut();
                s.tick = tick;
                s.hash = hash;
                s.ended = self.ends.ended();
                s.sleeping = sleeping;
            });
        }
        if transition.is_some() {
            return;
        }
        let now = self.playing(!crate::runs(self.attended, self.has_focus()));
        let mut slot = self.gfx.borrow_mut();
        let Some(g) = slot.as_mut() else {
            self.meter.skip_frame();
            return;
        };
        playing::tell(now);
        if !g.is_hidden() {
            let (state, tick) = (
                self.live.session().state(),
                self.live.session().tick_index(),
            );
            self.toasts.advance(ns);
            let ms = u32::try_from(ns / 1_000_000).unwrap_or(u32::MAX);
            if let Some(capture) = self.ui.frame::<G>(state, ms) {
                self.host.push(runtime::input::HostEvent::Capture(capture));
            }
            let started = Instant::now();
            let captions = match (&self.captions, crate::captions_on()) {
                (Some(c), true) => runtime::captions::audio_lines::<G>(c, state),
                (None, true) => self.caption_buf.lines(),
                _ => Vec::new(),
            };
            if !self.dev.overlay.is_shown() || !self.dev.overlay.is_profiler() {
                self.dev.profiler.invalidate_cache();
            }
            let rewind_shows = self.rewind.as_ref().is_some_and(|r| r.shows());
            let shown = self.dev.is_drawn()
                || self.toasts.is_shown()
                || !captions.is_empty()
                || self.controls.desk.is_shown()
                || rewind_shows;
            let curr = if shown || self.ui.shows() {
                runtime::overlay::copy_frame(&self.curr, &mut self.overlay);
                for warning in self.ui.draw::<G>(state, &mut self.overlay) {
                    web_sys::console::warn_1(&format!("ui: {warning:?}").into());
                }
                self.ui.draw_touch(&self.controls.desk, &mut self.overlay);
                let items = self.curr.items().len();
                let stats = self.meter.stats(tick, self.live.session().hash(), items);
                self.dev
                    .draw_into(&mut self.overlay, stats, self.meter.times(), G::SCREEN.size);
                if let Some(rewind) = self.rewind.as_ref() {
                    rewind.draw_on(&mut self.overlay, G::SCREEN.size);
                }
                self.toasts.draw_on(&mut self.overlay, G::SCREEN.size);
                let env = &self.ui.host().env;
                runtime::captions::draw_on(
                    &mut self.overlay,
                    &captions,
                    env.text_scale,
                    env.safe_area,
                    G::SCREEN.size,
                );
                &self.overlay
            } else {
                &self.curr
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
            let mut frame = self.plans.frame_3d::<G>(
                state,
                [&self.prev, curr],
                [&self.prev_3d, curr_3d],
                tick,
                frac,
            );
            let videos = self.video.as_mut().map(|video| {
                video.pump();
                video.frames()
            });
            if let Some(videos) = videos.as_ref() {
                frame = frame.with_videos(videos);
            }
            g.composer
                .set_detail(G::drawing(state).detail.level(Detail::Full));
            match g.present_game(&frame) {
                // A frame of a page that is not running passes no time, so the meter does not count it.
                Ok(_) if ns > 0 => {
                    self.meter.draw(nanos_since(started));
                    self.meter.frame(ns);
                    if let Some(cost) = self.cost.as_mut() {
                        cost.frame(ns, true, |_| {});
                    }
                }
                Ok(_) => self.meter.skip_frame(),
                Err(e) => {
                    self.meter.skip_frame();
                    show_fallback(&format!("drawing failed: {e:#}"))
                }
            }
            for line in g.composer.take_messages() {
                web_sys::console::warn_1(&line.into());
            }
            let sr_on = crate::screen_reader_on();
            if sr_on {
                let tree = self.ui.a11y_tree::<G>(state, self.announcer.active());
                self.a11y.update(&self.canvas, &tree, G::SCREEN.size);
            } else if self.a11y_was_on {
                self.a11y.clear();
            }
            self.a11y_was_on = sr_on;
        } else {
            self.meter.skip_frame();
        }
        g.window.request_redraw();
    }

    fn drain_a11y_events(&mut self, scrubbing: bool) {
        let events = self.a11y.take_events();
        if events.is_empty()
            || !crate::screen_reader_on()
            || self.moment.is_playback()
            || self.dev.console.is_open()
            || scrubbing
        {
            return;
        }
        let state = self.live.session().state();
        let tree = self.ui.a11y_tree::<G>(state, self.announcer.active());
        for (id, ev) in events {
            let Some(node) = tree.node(id) else { continue };
            if let Some(act) = crate::a11y::translate_dom_event(node, &ev) {
                let _ = self.ui.queue_a11y::<G>(state, node, &act);
            }
        }
    }

    fn observe_announcements(
        &mut self,
        listener: &render::present::Camera,
        listener_3d: Option<(fixed::WorldPos3, fixed::QuatFx)>,
    ) {
        let emit_live = crate::screen_reader_on();
        let capture_captions = crate::captions_on();
        if !emit_live && !capture_captions {
            return;
        }
        let events = self.live.session().events();
        let positions = self.live.session().event_positions();
        let positions_3d = self.live.session().event_positions_3d();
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
                let sound = self
                    .audio_owned
                    .contains(ev.kind)
                    .then(|| self.audio.as_ref()?.config().events.get(ev.kind))
                    .flatten()?;
                Some(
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
                )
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
            match (&mut self.captions, capture_captions) {
                (Some(c), true) => c.push_line(text, side),
                (None, true) => self.caption_buf.push_line(text, side),
                _ => {}
            }
        }
    }
}

/// Picks the browser locale from `<html lang>`, else `navigator.language`, else `"en"`.
fn browser_locale() -> locale::Locale {
    let win = web_sys::window();
    let tag = win
        .as_ref()
        .and_then(|w| w.document())
        .and_then(|d| d.document_element())
        .and_then(|el| el.get_attribute("lang"))
        .filter(|s| !s.trim().is_empty())
        .or_else(|| win.and_then(|w| w.navigator().language()))
        .filter(|s| !s.trim().is_empty());
    tag.and_then(|t| locale::Locale::parse(&t).ok())
        .unwrap_or_else(|| locale::Locale::parse("en").expect("static locale"))
}

/// Wall time since `start` in nanoseconds.
fn nanos_since(start: Instant) -> u64 {
    u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX)
}

impl<G: Game> ApplicationHandler<bool> for Player<G> {
    fn user_event(&mut self, _el: &ActiveEventLoop, hidden: bool) {
        self.visibility_changed(hidden);
    }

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
            match init_gfx(window.clone(), G::shaders()).await {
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
                self.host.viewport([s.width, s.height]);
                self.settling = SETTLING;
            }
            WindowEvent::RedrawRequested => self.frame(None),
            WindowEvent::Occluded(hidden) => self.background(hidden),
            // The text field took the focus, so the game still has it.
            WindowEvent::Focused(false) if self.text.as_ref().is_some_and(|t| t.is_focused()) => {
                self.focused = false;
                self.dev.reset_modifiers();
            }
            WindowEvent::Focused(focused) => {
                self.background(!focused);
                self.focused = focused;
                self.host.focus(focused);
                if !focused {
                    self.look_touch = None;
                    self.dev.reset_modifiers();
                    if let Some(touch) = self.touch.as_ref() {
                        touch.cancel();
                    }
                }
                self.sync_pointer_lock();
            }
            WindowEvent::CursorLeft { .. } => self.host.pointer_left(),
            WindowEvent::CursorMoved { position, .. } => {
                if let Some(event) = cursor_event(position.x, position.y) {
                    self.host.device(event);
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if self.dev.blocks_pointer() {
                    return;
                }
                let down = state == ElementState::Pressed;
                if down && self.wants_pointer_lock() && !self.canvas_pointer_locked() {
                    self.canvas.request_pointer_lock();
                }
                if down && let Some(audio) = self.audio.as_mut() {
                    audio.unlock();
                }
                if let Some(event) = mouse_button_event(button, state) {
                    self.host.device(event);
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                if self.dev.blocks_pointer() {
                    return;
                }
                if let Some(event) = wheel_event(&delta) {
                    self.host.device(event);
                }
            }
            WindowEvent::ModifiersChanged(mods) => {
                let s = mods.state();
                self.dev
                    .sync_modifiers(s.shift_key(), s.control_key(), s.alt_key(), s.super_key());
                if let Some(rewind) = self.rewind.as_mut() {
                    rewind.set_shift(s.shift_key());
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let down = event.state == ElementState::Pressed;
                if down && let Some(audio) = self.audio.as_mut() {
                    audio.unlock();
                }
                if let PhysicalKey::Code(
                    code @ (winit::keyboard::KeyCode::SuperLeft
                    | winit::keyboard::KeyCode::SuperRight),
                ) = event.physical_key
                {
                    self.dev
                        .set_super_key(code == winit::keyboard::KeyCode::SuperLeft, down);
                    if self.dev.console.is_open() {
                        return;
                    }
                } else {
                    let code = match event.physical_key {
                        PhysicalKey::Code(c) => key(c),
                        _ => None,
                    };
                    if down
                        && code == Some(runtime::input::KeyCode::Escape)
                        && self.controls.desk.is_adjusting()
                    {
                        self.controls.desk.finish();
                        return;
                    }
                    if self.dev.handle_key(
                        code,
                        down,
                        event.repeat,
                        event.text.as_deref(),
                        self.ui.host().editing(),
                        self.live.session(),
                    ) {
                        return;
                    }
                    if let (Some(rewind), Some(code)) = (self.rewind.as_mut(), code)
                        && rewind.handle_key(&mut self.live, code, down)
                    {
                        self.show_rewound();
                        return;
                    }
                    // F5 and F8 quick-save and quick-load when the game's saves allow them; they never reach the game.
                    if down
                        && !event.repeat
                        && !self.moment.is_playback()
                        && !self.ui.host().editing()
                        && let (Some(saves), PhysicalKey::Code(c)) =
                            (self.saves.as_mut(), event.physical_key)
                        && saves.key(c)
                    {
                        return;
                    }
                    if let Some(event) = key_event(&event.physical_key, event.state, event.repeat) {
                        self.host.device(event);
                    }
                }
            }
            _ => {}
        }
    }

    fn device_event(
        &mut self,
        _el: &ActiveEventLoop,
        _id: winit::event::DeviceId,
        event: winit::event::DeviceEvent,
    ) {
        if let winit::event::DeviceEvent::MouseMotion { delta: (dx, dy) } = event
            && self.wants_pointer_lock()
            && self.canvas_pointer_locked()
        {
            self.host
                .device(DeviceEvent::RawMouseDelta([dx as f32, dy as f32]));
        }
    }
}

/// [`run`] for one game type, as a registered game keeps it.
pub(crate) type RunFn = fn(
    web_sys::HtmlCanvasElement,
    u32,
    &'static str,
    u32,
    Vec<String>,
    Option<AudioPlayer<Box<dyn AudioBackend>>>,
    Option<GestureUnlockGuard>,
    Option<ui::Theme>,
    Option<locale::Catalog>,
    Vec<ui::a11y::AnnouncementSpec>,
    bool,
    bool,
    EntryServices,
) -> anyhow::Result<()>;

#[allow(clippy::too_many_arguments)]
pub(crate) fn run<G: Game + 'static>(
    canvas: web_sys::HtmlCanvasElement,
    checkpoint: u32,
    default_config: &'static str,
    seed: u32,
    sets: Vec<String>,
    audio: Option<AudioPlayer<Box<dyn AudioBackend>>>,
    audio_unlock: Option<GestureUnlockGuard>,
    theme: Option<ui::Theme>,
    catalog: Option<locale::Catalog>,
    announcements: Vec<ui::a11y::AnnouncementSpec>,
    use_shell_bindings: bool,
    force_unattended: bool,
    services: EntryServices,
) -> anyhow::Result<()> {
    let page = (canvas, checkpoint, default_config, seed, sets);
    let shell = (audio, audio_unlock, use_shell_bindings, force_unattended);
    run_with::<G>(page, shell, (theme, catalog, announcements), None, services)
}

/// [`run`] for a game with saves: its slots in `localStorage` ([`crate::saves::on_page`]).
#[allow(clippy::too_many_arguments)]
pub(crate) fn run_saving<G: game::save::SaveGame + 'static>(
    canvas: web_sys::HtmlCanvasElement,
    checkpoint: u32,
    default_config: &'static str,
    seed: u32,
    sets: Vec<String>,
    audio: Option<AudioPlayer<Box<dyn AudioBackend>>>,
    audio_unlock: Option<GestureUnlockGuard>,
    theme: Option<ui::Theme>,
    catalog: Option<locale::Catalog>,
    announcements: Vec<ui::a11y::AnnouncementSpec>,
    use_shell_bindings: bool,
    force_unattended: bool,
    services: EntryServices,
) -> anyhow::Result<()> {
    let page = (canvas, checkpoint, default_config, seed, sets);
    let shell = (audio, audio_unlock, use_shell_bindings, force_unattended);
    let hook = runtime::game_saves::hook::<G, _>(crate::saves::on_page(G::NAME));
    run_with::<G>(
        page,
        shell,
        (theme, catalog, announcements),
        Some(hook),
        services,
    )
}

/// The page's part of a start: the canvas, checkpoint tick, default config, seed and overrides.
type PageArgs = (
    web_sys::HtmlCanvasElement,
    u32,
    &'static str,
    u32,
    Vec<String>,
);
/// The player's part: audio and its unlock listeners, the shell's bindings, and whether it runs without focus.
type ShellArgs = (
    Option<AudioPlayer<Box<dyn AudioBackend>>>,
    Option<GestureUnlockGuard>,
    bool,
    bool,
);
/// The game's UI part: its theme, its string catalog and host-side announcement rules.
type A11yArgs = (
    Option<ui::Theme>,
    Option<locale::Catalog>,
    Vec<ui::a11y::AnnouncementSpec>,
);

fn run_with<G: Game + 'static>(
    (canvas, checkpoint, default_config, seed, sets): PageArgs,
    (audio, audio_unlock, use_shell_bindings, force_unattended): ShellArgs,
    (theme, catalog, announcements): A11yArgs,
    saves: Option<Box<dyn runtime::game_saves::SaveHook<G>>>,
    services: EntryServices,
) -> anyhow::Result<()> {
    let entry = ENTRY.with(|e| e.borrow_mut().take());
    let entry = entry
        .map(|name| game::launch::entry_named::<G>(&name))
        .transpose()
        .map_err(|e| anyhow::anyhow!(e))?;
    let mut attended = !force_unattended && crate::attended(&sets);
    let common = Common {
        seed,
        sets,
        ..Common::default()
    };
    let (mut live, moment) = match MOMENT.with(|m| m.borrow_mut().take()) {
        Some((fragment, file)) => {
            let (session, verdict) = crate::moment::moment_session::<G>(&fragment, file.as_deref())
                .map_err(|e| anyhow::anyhow!(e))?;
            // A moment is watched, not played: it runs without focus once unpaused.
            attended = false;
            let moment = crate::moment::MomentPlay::from_link(&fragment, &session, verdict);
            (Live::<G>::playback(session), moment)
        }
        None => {
            let session = session_at::<G>(default_config, &common, 0)?;
            let entry = entry.unwrap_or(0);
            let mut driver = web_driver::<G>();
            runtime::game_saves::list_saves_at_launch(driver.as_mut(), saves.as_deref());
            let live = Live::<G>::from_session_at(session, driver, SNAPSHOT_EVERY, entry)?;
            (live, crate::moment::MomentPlay::live())
        }
    };
    if !moment.is_playback() {
        live.set_services(services.host::<G, _>(LocalStorage)?);
    }
    let session = live.session();
    let progress = web_progress::<G>();
    let (mut prev, mut curr) = (DrawList::default(), DrawList::default());
    let (mut prev_3d, mut curr_3d) = (DrawList3d::new(), DrawList3d::new());
    let layouts = PageTouchLayout::new(LocalStorage, G::NAME);
    let controls = WebTouchControls::for_game::<G>(!moment.is_playback(), Some(Box::new(layouts)));
    let (service_text, spots) = (live.service_text(), controls.desk.controls());
    let on = (Platform::default(), None, service_text, spots, None);
    let tick = session.tick_index();
    draw::<G>(session.state(), progress.progress(), on, tick, &mut prev);
    draw::<G>(session.state(), progress.progress(), on, tick, &mut curr);
    draw_3d::<G>(session.state(), progress.progress(), on, tick, &mut prev_3d);
    draw_3d::<G>(session.state(), progress.progress(), on, tick, &mut curr_3d);
    let plans = Plans::new::<G>(session.state());
    STATUS.with(|s| {
        *s.borrow_mut() = Status {
            tick: session.tick_index(),
            hash: session.hash().to_hex(),
            checkpoint: None,
            ended: None,
            sleeping: G::tick_scale(session.state()) > 1,
            editing: false,
            verdict: moment.verdict(),
        }
    });
    let (bindings_rev, map) = BINDINGS.with(|b| b.borrow().clone());
    let saves = saves.map(|hook| crate::saves::PageSaves::new(hook, &map));
    let map = crate::game_live_bindings::<G>(&map, use_shell_bindings)?;
    let text_queue: FieldQueue = Rc::new(RefCell::new(Vec::new()));
    let text = FieldListeners::attach(&canvas, Rc::clone(&text_queue)).ok();
    let touch = CanvasTouch::attach(&canvas, G::TOUCH).ok();
    let audio = audio.map(|mut audio| {
        if let Some(settings) = G::audio_settings(session.state()) {
            apply_shell_settings(&mut audio, settings);
        }
        audio
    });
    let mut captions = audio
        .as_ref()
        .map(|a| audio::captions::Captions::new(a.config()));
    let mut audio_rules = Vec::new();
    if let Some(a) = audio.as_ref() {
        for (kind, s) in &a.config().events {
            if let Some(politeness) = s.announce {
                audio_rules.push(ui::a11y::AnnouncementSpec {
                    event: kind.clone(),
                    politeness,
                    key: s.caption_key.clone().unwrap_or_default(),
                    key_left: None,
                    key_right: None,
                    fallback_text: s.caption.clone(),
                    cooldown_ms: None,
                    range: None,
                    emit_caption: s.caption.is_some() || s.caption_key.is_some(),
                });
            }
        }
    }
    let (merged, audio_owned) =
        merge_announcements(&audio_rules, G::announcements(), &announcements);
    let announcer = ui::a11y::Announcer::new(merged);
    if let (Some(caps), Some(a)) = (captions.as_mut(), audio.as_ref()) {
        caps.skip_events(
            a.config()
                .events
                .keys()
                .filter(|k| announcer.handles(k))
                .cloned()
                .collect(),
        );
    }
    let mut env = ui::UiEnv::headless();
    env.locale = browser_locale();
    let motion_sensor = (G::MOTION && !moment.is_playback())
        .then(crate::motion::MotionSensor::start)
        .flatten();
    let document = canvas
        .owner_document()
        .ok_or_else(|| anyhow::anyhow!("canvas has no document"))?;
    let el = EventLoop::<bool>::with_user_event().build()?;
    let tab = TabLifecycle::new(document.hidden());
    let visibility = VisibilityListener::attach(document, el.create_proxy())
        .map_err(|error| anyhow::anyhow!("could not watch tab visibility: {error:?}"))?;
    let player = Player {
        captions,
        caption_buf: runtime::captions::CaptionBuffer::default(),
        announcer,
        audio_owned,
        a11y: crate::a11y_dom::DomMirror::default(),
        a11y_was_on: false,
        canvas,
        live,
        background_since: None,
        tab,
        _visibility: visibility,
        gfx: Rc::new(RefCell::new(None)),
        started: false,
        attended,
        focused: false,
        clock: TickClock::new(G::TICK_RATE),
        input: LiveInput::new(map, [1280, 720]),
        host: WebInput::new(),
        gamepads: WebGamepads::new().ok(),
        touch,
        controls,
        motion: MotionSampler::default(),
        motion_sensor,
        text,
        text_focus: FieldFocus::default(),
        text_queue,
        use_shell_bindings,
        bindings_rev,
        audio,
        _audio_unlock: audio_unlock,
        video: (!G::videos().is_empty()).then(|| {
            let pump = crate::video::WebPump::new();
            crate::video::VideoPlayback::new(G::videos(), G::TICK_RATE, pump)
        }),
        ends: crate::EndHistory::default(),
        checkpoint,
        default_config,
        last_frame: Instant::now(),
        prev,
        curr,
        prev_3d,
        curr_3d,
        look_touch: None,
        plans,
        dev: WebDevTools::for_game::<G>(),
        meter: OverlayMeter::default(),
        cost: runtime::frame_cost::CostMeter::for_game::<G>(moment.is_playback(), false),
        overlay: DrawList::default(),
        progress,
        toasts: Toasts::default(),
        ui: RunnerUi::new(
            ui::Host::new(theme.unwrap_or_default(), catalog, env, G::TICK_RATE),
            [1280, 720],
        ),
        moment,
        rewind: runtime::rewind::AVAILABLE.then(runtime::rewind::Rewind::new),
        insets: None,
        angle: None,
        settling: SETTLING,
        place: WindowPlace::default(),
        platform: Platform::default(),
        saves,
    };
    el.set_control_flow(ControlFlow::Wait);
    el.spawn_app(player);
    Ok(())
}

/// The launch driver for a game with `Game::LAUNCH_CONTEXT`: its profile in `localStorage`, the browser's clock,
/// no capabilities (owner decision, E4 rule 15) and a fresh seed for every session (rule 13). `None` for others.
fn web_driver<G: Game>() -> Option<LaunchDriver<WebProfile<LocalStorage>, BrowserClock>> {
    if !G::LAUNCH_CONTEXT {
        return None;
    }
    let store = WebProfile::new(LocalStorage, G::NAME);
    let caps = game::launch::Capabilities::none();
    let (driver, warning) =
        LaunchDriver::live::<G>(Some(store), BrowserClock, caps, SeedPolicy::Entropy);
    if let Some(warning) = warning {
        web_sys::console::warn_1(&format!("profile: {warning}").into());
    }
    Some(driver)
}

/// What a picture needs from the page: the platform, the window in the game's pixels, and what the game's
/// services know, where the touch controls are, and what frames cost.
type OnPage<'a> = (
    Platform,
    Option<game::WindowView>,
    Option<&'a dyn game::signal::ServiceText>,
    Option<TouchControls>,
    Option<&'a game::FrameCost>,
);

/// Draws `state` as the browser shows it: with no safe view, the device's saved `record`, and what [`OnPage`] holds.
fn draw<G: Game>(
    state: &G::State,
    record: &dyn Record,
    (platform, window, services, touch, cost): OnPage,
    tick: u32,
    out: &mut DrawList,
) {
    let ctx = DrawCtx {
        record,
        platform,
        screen: window.map(|w| w.shown),
        window,
        services,
        tick,
        touch,
        cost,
        shapes_3d: runtime::drawing::shapes_3d::<G>(),
        ..DrawCtx::plain()
    };
    G::draw_with(state, &ctx, out);
}

fn draw_3d<G: Game>(
    state: &G::State,
    record: &dyn Record,
    (platform, window, services, touch, cost): OnPage,
    tick: u32,
    out: &mut DrawList3d,
) {
    let ctx = DrawCtx {
        record,
        platform,
        screen: window.map(|w| w.shown),
        window,
        services,
        tick,
        touch,
        cost,
        shapes_3d: runtime::drawing::shapes_3d::<G>(),
        ..DrawCtx::plain()
    };
    G::draw_3d_with(state, &ctx, out);
}

/// The page's safe-area insets in drawable pixels (left, top, right, bottom), read from a hidden fixed probe padded
/// by `env(safe-area-inset-*)` (made once), and whether the page is on a phone; zero and false when the browser
/// cannot say.
fn read_insets() -> ([u32; 4], bool) {
    use wasm_bindgen::JsCast;
    let Some(window) = web_sys::window() else {
        return ([0; 4], false);
    };
    let phone = {
        let coarse = window
            .match_media("(pointer: coarse)")
            .ok()
            .flatten()
            .is_some_and(|m| m.matches());
        let side = window.screen().ok().map_or(f64::INFINITY, |s| {
            let (w, h) = (s.width().unwrap_or(0), s.height().unwrap_or(0));
            f64::from(w.min(h))
        });
        crate::screen::is_phone(coarse, side)
    };
    let Some(document) = window.document() else {
        return ([0; 4], phone);
    };
    let probe = document.get_element_by_id("linterna-safe-area").or_else(|| {
        let probe = document.create_element("div").ok()?;
        probe.set_id("linterna-safe-area");
        let style = "position:fixed;left:0;top:0;width:0;height:0;visibility:hidden;pointer-events:none;\
            padding:env(safe-area-inset-top) env(safe-area-inset-right) env(safe-area-inset-bottom) \
            env(safe-area-inset-left)";
        probe.set_attribute("style", style).ok()?;
        document.body()?.append_child(&probe).ok()?;
        Some(probe)
    });
    let Some(style) = probe.and_then(|p| {
        window
            .get_computed_style(&p.unchecked_into())
            .ok()
            .flatten()
    }) else {
        return ([0; 4], phone);
    };
    let css = |side: &str| {
        let value = style
            .get_property_value(&format!("padding-{side}"))
            .unwrap_or_default();
        value.trim_end_matches("px").parse::<f64>().unwrap_or(0.0)
    };
    let ratio = window.device_pixel_ratio();
    let insets =
        crate::screen::css_insets(css("left"), css("top"), css("right"), css("bottom"), ratio);
    (insets, phone)
}

/// The game's achievements and high scores in the page's `localStorage`; an unreadable record is set aside and
/// reported on the console.
fn web_progress<G: Game>() -> ProgressKeeper<WebProgress<LocalStorage>> {
    let store = WebProgress::new(LocalStorage, G::NAME);
    let (keeper, warning) =
        ProgressKeeper::for_run(store, G::achievements(), G::score_tables(), false);
    if let Some(warning) = warning {
        web_sys::console::error_1(&format!("achievements and scores: {warning}").into());
    }
    keeper
}

/// The game's audio player on Web Audio (silent when the browser has none), with the gesture listeners that unlock it.
pub(crate) fn web_audio(
    canvas: &web_sys::HtmlCanvasElement,
    game: &str,
) -> (
    Option<AudioPlayer<Box<dyn AudioBackend>>>,
    Option<GestureUnlockGuard>,
) {
    let (backend, unlock_guard) = match audio::WebBackend::try_new() {
        Ok(web_backend) => {
            let guard = GestureUnlockGuard::attach(canvas, web_backend.context().clone());
            (Box::new(web_backend) as Box<dyn AudioBackend>, guard)
        }
        Err(err) => (audio::backend_or_silent(Err(err)), None),
    };
    // A built-in game's sounds, or else a registered game's.
    let player = if crate::GAMES.contains(&game) {
        crate::game_audio_player(game, backend)
    } else {
        crate::registered_audio_player(game, backend)
    };
    let audio = match player {
        Some(Ok(player)) => Some(player),
        Some(Err(e)) => {
            web_sys::console::error_1(&format!("sound is off: {e:#}").into());
            None
        }
        None => None,
    };
    (audio, unlock_guard)
}

pub fn start(canvas_id: &str, game: &str, seed: u32, sets: Vec<String>) -> anyhow::Result<()> {
    let canvas = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id(canvas_id))
        .and_then(|e| e.dyn_into::<web_sys::HtmlCanvasElement>().ok())
        .ok_or_else(|| anyhow::anyhow!("no canvas with id {canvas_id:?}"))?;
    let at = crate::checkpoint_tick(game);
    RUNNING_GAME.with(|running| *running.borrow_mut() = Some(game.to_string()));
    #[cfg(feature = "test-store")]
    crate::services::show_banner();
    match game {
        #[cfg(feature = "pong")]
        "pong" => {
            let (audio, unlock_guard) = web_audio(&canvas, game);
            run::<pong::Pong>(
                canvas,
                at,
                include_str!("../../pong/pong.json"),
                seed,
                sets,
                audio,
                unlock_guard,
                None,
                None,
                Vec::new(),
                false,
                false,
                EntryServices::default(),
            )
        }
        #[cfg(feature = "lantern")]
        "lantern" => {
            let default = include_str!("../../lantern/lantern.json");
            run::<lantern::Lantern>(
                canvas,
                at,
                default,
                seed,
                sets,
                None,
                None,
                None,
                None,
                Vec::new(),
                false,
                false,
                EntryServices::default(),
            )
        }
        #[cfg(feature = "playground")]
        "playground" => {
            let default = include_str!("../../playground/playground.json");
            run::<playground::Playground>(
                canvas,
                at,
                default,
                seed,
                sets,
                None,
                None,
                None,
                None,
                Vec::new(),
                false,
                true,
                EntryServices::default(),
            )
        }
        #[cfg(feature = "teatime")]
        "teatime" => {
            let (audio, unlock_guard) = web_audio(&canvas, game);
            let default = crate::TEATIME_CONFIG;
            run::<teatime::Teatime>(
                canvas,
                at,
                default,
                seed,
                sets,
                audio,
                unlock_guard,
                None,
                None,
                Vec::new(),
                false,
                false,
                EntryServices::default(),
            )
        }
        other => {
            let Some(entry) = crate::registry::registered(other) else {
                anyhow::bail!("{}", crate::registry::unknown(other));
            };
            if let Some(json) = entry.bindings {
                set_bindings(ActionMap::from_json(json)?);
            }
            let (audio, unlock_guard) = match entry.has_audio() {
                true => web_audio(&canvas, game),
                false => (None, None),
            };
            (entry.run)(
                canvas,
                at,
                entry.config,
                seed,
                sets,
                audio,
                unlock_guard,
                entry.ui_theme.map(|f| f()),
                entry.ui_strings.map(|f| f()),
                entry.announcements.map_or_else(Vec::new, |f| f()),
                entry.shell_bindings,
                entry.unattended,
                entry.services,
            )
        }
    }
}
