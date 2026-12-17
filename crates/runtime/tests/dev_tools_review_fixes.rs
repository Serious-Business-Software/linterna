//! Regression tests for Round 1 adversarial review fixes:
//! 1. `RunnerUi::clear_pointer` cancels active UI mouse presses and pending touches without
//!    synthesizing `UiAction::Activate` on the next tick.
//! 2. `Profiler::cached_summary` refreshes immediately on empty-to-nonempty transition and after
//!    `invalidate_cache` (e.g. hiding and reopening the profiler view).
//! 3. `route_dev_key` / `DevConsole::sync_passive_key` consumes held close-key (`Escape` and
//!    `Backquote`) auto-repeats while `ui_editing == true`.
//! 4. `state ""` handles empty/singular object and array roots plus many-key truncation past
//!    `MAX_OUTPUT_LINE_CHARS`.

use fixed::Fx;
use game::profile::{ScopeSample, TickProfile};
use game::session::Session;
use game::widget::{Place, UiTree};
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View, WidgetId};
use pong::{Pong, PongConfig};
use runtime::bindings::MouseButton;
use runtime::console::{
    ConsoleTarget, DevConsole, DevKeyEvent, MAX_OUTPUT_LINE_CHARS, route_dev_key,
};
use runtime::input::{DeviceEvent as D, HostEvent, KeyCode, TouchPhase};
use runtime::overlay::DebugOverlay;
use runtime::profiler::Profiler;
use runtime::runner_ui::RunnerUi;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, Serialize)]
struct ButtonState;

struct ButtonGame;

impl Game for ButtonGame {
    type Config = ();
    type State = ButtonState;
    const NAME: &'static str = "ui-button-clear-pointer-test";
    const TICK_RATE: u32 = 60;

    fn init(_config: &Self::Config, _seed: u32) -> Result<Self::State, ConfigError> {
        Ok(ButtonState)
    }
    fn tick(_state: &mut Self::State, _inputs: &Inputs, _ctx: &mut TickCtx) {}
    fn hash(_state: &Self::State, _h: &mut StateHasher) {}
    fn draw(_state: &Self::State, _out: &mut DrawList) {}
    fn view(_state: &Self::State) -> View {
        View {
            center: fixed::WorldPos::default(),
            half_height: Fx::from_int(10),
        }
    }
    fn ui(_state: &Self::State, tree: &mut UiTree) {
        tree.screen(
            WidgetId::of("root", 0),
            Place::screen(Default::default()),
            |n| {
                n.button(WidgetId::of("go", 0), "Go");
            },
        );
    }
}

#[test]
fn runner_ui_clear_pointer_cancels_active_press_and_touches_without_activating() {
    let viewport = [1280, 720];
    let host = ui::Host::new(
        ui::Theme::default(),
        None,
        ui::UiEnv::headless(),
        ButtonGame::TICK_RATE,
    );
    let mut ui = RunnerUi::new(host, viewport);
    let state = ButtonState;
    let _ = ui.frame::<ButtonGame>(&state, 16);

    // Press left mouse button over the button in tick 0.
    let btn_px = [24.0, 24.0];
    ui.ingest(
        &[
            HostEvent::Device(D::Pointer(btn_px)),
            HostEvent::Device(D::MouseButton(MouseButton::Left, true)),
        ],
        viewport,
    );
    let mut tick0 = Inputs::default();
    let _ = ui.tick::<ButtonGame>(&state, &mut tick0);
    assert_eq!(tick0.ui, None, "press alone must not activate yet");

    // Console opens while mouse button is still held (plus a touch arrives): clear_pointer must
    // cancel the press and drop pending touches without synthesizing UiAction::Activate.
    ui.ingest(
        &[HostEvent::Device(D::Touch {
            id: 7,
            phase: TouchPhase::Start,
            px: btn_px,
        })],
        viewport,
    );
    ui.clear_pointer();

    let mut tick1 = Inputs::default();
    let _ = ui.tick::<ButtonGame>(&state, &mut tick1);
    assert_eq!(
        tick1.ui, None,
        "suppressing held mouse button on console open must not synthesize a UI click"
    );

    // Releasing the mouse later also produces no spurious activation, and a fresh click still works.
    ui.ingest(
        &[HostEvent::Device(D::MouseButton(MouseButton::Left, false))],
        viewport,
    );
    let mut tick2 = Inputs::default();
    let _ = ui.tick::<ButtonGame>(&state, &mut tick2);
    assert_eq!(tick2.ui, None);

    // Sanity: a genuine press+release over the same coordinates DOES activate the button.
    ui.ingest(
        &[
            HostEvent::Device(D::Pointer(btn_px)),
            HostEvent::Device(D::MouseButton(MouseButton::Left, true)),
        ],
        viewport,
    );
    let mut tick3 = Inputs::default();
    let _ = ui.tick::<ButtonGame>(&state, &mut tick3);
    ui.ingest(
        &[HostEvent::Device(D::MouseButton(MouseButton::Left, false))],
        viewport,
    );
    let mut tick4 = Inputs::default();
    let _ = ui.tick::<ButtonGame>(&state, &mut tick4);
    assert_eq!(
        tick4.ui,
        Some(game::UiAction::Activate(WidgetId::of("go", 0))),
        "normal press+release over the button must activate it"
    );
}

fn single_scope_profile(duration_ns: u64) -> TickProfile {
    TickProfile {
        scopes: vec![ScopeSample {
            name: "tick",
            parent: None,
            depth: 0,
            start_ns: 0,
            duration_ns,
        }],
        dropped: 0,
    }
}

#[test]
fn cached_summary_refreshes_from_empty_and_after_invalidate_cache() {
    let mut profiler = Profiler::with_window(16);

    // Drawing on frame 0 before any ticks caches empty; once a tick arrives it refreshes immediately.
    assert_eq!(profiler.cached_summary().ticks, 0);
    profiler.record_tick(0, 100_000, single_scope_profile(100_000));
    assert_eq!(
        profiler.cached_summary().ticks,
        1,
        "empty cached summary must refresh as soon as the first tick arrives"
    );

    // Record newer ticks while profiler panel is hidden, invalidate_cache on hide/reopen -> immediate refresh.
    profiler.record_tick(1, 500_000, single_scope_profile(500_000));
    assert_eq!(profiler.cached_summary().ticks, 1);
    profiler.invalidate_cache();
    let reopened = profiler.cached_summary();
    assert_eq!(reopened.ticks, 2);
    assert_eq!(reopened.tick_p99_ns, 500_000);
}

#[test]
fn route_dev_key_consumes_close_key_repeats_while_ui_editing() {
    let session = Session::<Pong>::new(PongConfig::default(), 1, 60).unwrap();
    let profiler = Profiler::new();
    let mut console = DevConsole::for_game::<Pong>();
    let mut overlay = DebugOverlay::for_game::<Pong>(false);
    let mut console_opened = false;

    let ev = |key, down, repeat, ui_editing| DevKeyEvent {
        key,
        down,
        repeat,
        text: None,
        ui_editing,
    };

    // Open console, close with Escape, then send Escape repeat + release while ui_editing == true.
    assert!(route_dev_key(
        &mut console,
        &mut overlay,
        &profiler,
        &mut console_opened,
        ev(Some(KeyCode::Backquote), true, false, false),
        ConsoleTarget::Desktop,
        &session,
    ));
    assert!(route_dev_key(
        &mut console,
        &mut overlay,
        &profiler,
        &mut console_opened,
        ev(Some(KeyCode::Backquote), false, false, false),
        ConsoleTarget::Desktop,
        &session,
    ));
    assert!(route_dev_key(
        &mut console,
        &mut overlay,
        &profiler,
        &mut console_opened,
        ev(Some(KeyCode::Escape), true, false, false),
        ConsoleTarget::Desktop,
        &session,
    ));
    assert!(!console.is_open());
    assert!(
        route_dev_key(
            &mut console,
            &mut overlay,
            &profiler,
            &mut console_opened,
            ev(Some(KeyCode::Escape), true, true, true),
            ConsoleTarget::Desktop,
            &session,
        ),
        "Escape auto-repeat after closing must stay consumed even while ui_editing is true"
    );
    assert!(route_dev_key(
        &mut console,
        &mut overlay,
        &profiler,
        &mut console_opened,
        ev(Some(KeyCode::Escape), false, false, true),
        ConsoleTarget::Desktop,
        &session,
    ));
    assert!(!route_dev_key(
        &mut console,
        &mut overlay,
        &profiler,
        &mut console_opened,
        ev(Some(KeyCode::Escape), true, false, true),
        ConsoleTarget::Desktop,
        &session,
    ));

    // Same for Backquote close + Backquote repeat + release while ui_editing == true.
    assert!(route_dev_key(
        &mut console,
        &mut overlay,
        &profiler,
        &mut console_opened,
        ev(Some(KeyCode::Backquote), true, false, false),
        ConsoleTarget::Desktop,
        &session,
    ));
    assert!(route_dev_key(
        &mut console,
        &mut overlay,
        &profiler,
        &mut console_opened,
        ev(Some(KeyCode::Backquote), false, false, false),
        ConsoleTarget::Desktop,
        &session,
    ));
    assert!(route_dev_key(
        &mut console,
        &mut overlay,
        &profiler,
        &mut console_opened,
        ev(Some(KeyCode::Backquote), true, false, false),
        ConsoleTarget::Desktop,
        &session,
    ));
    assert!(!console.is_open());
    assert!(
        route_dev_key(
            &mut console,
            &mut overlay,
            &profiler,
            &mut console_opened,
            ev(Some(KeyCode::Backquote), true, true, true),
            ConsoleTarget::Desktop,
            &session,
        ),
        "Backquote auto-repeat after closing must stay consumed even while ui_editing is true"
    );
    assert!(route_dev_key(
        &mut console,
        &mut overlay,
        &profiler,
        &mut console_opened,
        ev(Some(KeyCode::Backquote), false, false, true),
        ConsoleTarget::Desktop,
        &session,
    ));
    assert!(!route_dev_key(
        &mut console,
        &mut overlay,
        &profiler,
        &mut console_opened,
        ev(Some(KeyCode::Backquote), true, false, true),
        ConsoleTarget::Desktop,
        &session,
    ));
}

struct MapGame;

impl Game for MapGame {
    type Config = usize;
    type State = BTreeMap<String, u32>;
    const NAME: &'static str = "map-state-root-test";
    const TICK_RATE: u32 = 60;

    fn init(config: &Self::Config, _seed: u32) -> Result<Self::State, ConfigError> {
        let mut map = BTreeMap::new();
        for i in 0..*config {
            map.insert(format!("field_{i:04}"), i as u32);
        }
        Ok(map)
    }
    fn tick(_state: &mut Self::State, _inputs: &Inputs, _ctx: &mut TickCtx) {}
    fn hash(_state: &Self::State, _h: &mut StateHasher) {}
    fn draw(_state: &Self::State, _out: &mut DrawList) {}
    fn view(_state: &Self::State) -> View {
        View {
            center: fixed::WorldPos::default(),
            half_height: Fx::from_int(10),
        }
    }
}

struct VecGame;

impl Game for VecGame {
    type Config = usize;
    type State = Vec<u32>;
    const NAME: &'static str = "vec-state-root-test";
    const TICK_RATE: u32 = 60;

    fn init(config: &Self::Config, _seed: u32) -> Result<Self::State, ConfigError> {
        Ok((0..(*config as u32)).collect())
    }
    fn tick(_state: &mut Self::State, _inputs: &Inputs, _ctx: &mut TickCtx) {}
    fn hash(_state: &Self::State, _h: &mut StateHasher) {}
    fn draw(_state: &Self::State, _out: &mut DrawList) {}
    fn view(_state: &Self::State) -> View {
        View {
            center: fixed::WorldPos::default(),
            half_height: Fx::from_int(10),
        }
    }
}

#[test]
fn state_root_handles_empty_singular_and_many_key_truncation() {
    let mut console = DevConsole::new(true);
    let mut overlay = DebugOverlay::new(false, true);
    let profiler = Profiler::new();

    let empty_obj = Session::<MapGame>::new(0, 1, 60).unwrap();
    console.execute(
        "state \"\"",
        &empty_obj,
        &mut overlay,
        &profiler,
        ConsoleTarget::Desktop,
    );
    assert_eq!(console.output().back().unwrap(), "object (0 keys)");

    let one_obj = Session::<MapGame>::new(1, 1, 60).unwrap();
    console.execute(
        "state \"\"",
        &one_obj,
        &mut overlay,
        &profiler,
        ConsoleTarget::Desktop,
    );
    assert_eq!(
        console.output().back().unwrap(),
        "object (1 key): \"field_0000\""
    );

    let many_obj = Session::<MapGame>::new(200, 1, 60).unwrap();
    console.execute(
        "state \"\"",
        &many_obj,
        &mut overlay,
        &profiler,
        ConsoleTarget::Desktop,
    );
    let many_line = console.output().back().unwrap();
    assert!(many_line.starts_with("object (200 keys): "));
    assert!(many_line.chars().count() <= MAX_OUTPUT_LINE_CHARS);
    assert!(many_line.ends_with("..."));

    let empty_arr = Session::<VecGame>::new(0, 1, 60).unwrap();
    console.execute(
        "state \"\"",
        &empty_arr,
        &mut overlay,
        &profiler,
        ConsoleTarget::Desktop,
    );
    assert_eq!(console.output().back().unwrap(), "array (0 items)");

    let one_arr = Session::<VecGame>::new(1, 1, 60).unwrap();
    console.execute(
        "state \"\"",
        &one_arr,
        &mut overlay,
        &profiler,
        ConsoleTarget::Desktop,
    );
    assert_eq!(console.output().back().unwrap(), "array (1 item)");
}
