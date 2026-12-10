//! Conformance test 42 of the UI toolkit contract, run natively: one scripted trace of a tap and keyboard menu
//! navigation, fed through the web player's input path (the browser key and touch translation, `WebInput`'s queue,
//! `LiveInput` and the runners' shared `RunnerUi`) and through the desktop window's path (`RunnerInput` and the same
//! `RunnerUi`), records the same `Inputs` tick for tick. The in-browser run of this trace is not automated here.

use fixed::{Fx, WorldPos};
use game::session::Session;
use game::widget::{Anchor, Place, UiEvent, ui_tick};
use game::{
    ConfigError, DrawList, Game, Inputs, Space, StateHasher, TickCtx, UiAction, UiState, UiTree,
    View, WidgetId,
};
use render::present::Camera;
use runtime::bindings::ActionMap as LegacyMap;
use runtime::input::{
    CanvasMetrics, DefaultResolver, DeviceEvent, KeyCode, LiveInput, RunnerInput, TouchPhase,
};
use runtime::runner_ui::RunnerUi;
use serde::{Deserialize, Serialize};
use ui::{Strings, Theme, UiEnv, UiView, layout};
use web::input::WebInput;
use web::touch::{BrowserTouch, TouchQueue};
use winit::keyboard::KeyCode as WinitKeyCode;

const VIEWPORT: [u32; 2] = [1280, 720];
const MENU: WidgetId = WidgetId::of("menu", 0);
const PLAY: WidgetId = WidgetId::of("menu.play", 0);
const LOAD: WidgetId = WidgetId::of("menu.load", 0);
const QUIT: WidgetId = WidgetId::of("menu.quit", 0);

#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
struct NoConfig {}

#[derive(Clone, Debug, Default, Serialize)]
struct MenuState {
    ui: UiState,
    played: u32,
    quit: u32,
}

struct Menu;

impl Game for Menu {
    type Config = NoConfig;
    type State = MenuState;
    const NAME: &'static str = "menu";
    const TICK_RATE: u32 = 60;
    fn init(_config: &NoConfig, _seed: u32) -> Result<MenuState, ConfigError> {
        Ok(MenuState::default())
    }
    fn tick(state: &mut MenuState, inputs: &Inputs, ctx: &mut TickCtx) {
        match ui_tick::<Menu>(state, inputs, ctx, |s| &mut s.ui) {
            Some(UiEvent::Activated(PLAY)) => state.played += 1,
            Some(UiEvent::Activated(QUIT)) => state.quit += 1,
            _ => {}
        }
    }
    fn hash(state: &MenuState, h: &mut StateHasher) {
        state.ui.hash_into(h);
        h.write_u32(state.played);
        h.write_u32(state.quit);
    }
    fn draw(_state: &MenuState, _out: &mut DrawList) {}
    fn view(_state: &MenuState) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::from_int(5),
        }
    }
    fn ui(state: &MenuState, ui: &mut UiTree) {
        ui.begin(&state.ui);
        ui.screen(MENU, Place::screen(Anchor::Center), |n| {
            n.column(|n| {
                n.button(PLAY, "Play");
                n.button(LOAD, "Load").enabled(false);
                n.button(QUIT, "Quit");
            });
        });
        ui.capture_navigation(true);
    }
}

/// One frame of the trace: a tap at a point (drawable pixels), or a key going down or up.
#[derive(Clone, Copy, Debug)]
enum Step {
    Tap([f32; 2]),
    Key(KeyCode, WinitKeyCode, bool),
}

fn camera() -> Camera {
    Camera::follow(WorldPos::default(), 10., 16. / 9.)
}

fn host() -> RunnerUi {
    let host = ui::Host::new(Theme::default(), None, UiEnv::headless(), Menu::TICK_RATE);
    RunnerUi::new(host, VIEWPORT)
}

fn map() -> runtime::input::ActionMap {
    web::live_bindings(&LegacyMap::default(), false).unwrap()
}

/// The middle of Play, as the host lays the menu out.
fn play_center() -> [f32; 2] {
    let state = MenuState::default();
    let tree = UiTree::of::<Menu>(&state);
    let env = UiEnv::headless();
    let strings = Strings::new(None, &env.locale);
    let view = Menu::view(&state);
    let (laid, _) = layout(
        &tree,
        &Theme::default(),
        &env,
        &strings,
        &UiView::new(),
        Some(&view),
    );
    let [x, y, w, h] = laid.rect(PLAY).unwrap().to_px();
    [(x + w / 2) as f32, (y + h / 2) as f32]
}

fn trace() -> Vec<Step> {
    let down = |k, w| Step::Key(k, w, true);
    let up = |k, w| Step::Key(k, w, false);
    vec![
        Step::Tap(play_center()),
        down(KeyCode::KeyS, WinitKeyCode::KeyS),
        up(KeyCode::KeyS, WinitKeyCode::KeyS),
        down(KeyCode::Space, WinitKeyCode::Space),
        up(KeyCode::Space, WinitKeyCode::Space),
    ]
}

/// The web player's path: browser touches through the canvas queue (a 640 by 360 CSS canvas drawn at 1280 by 720),
/// keys through `WebInput`, one frame and one tick per step.
fn web() -> Session<Menu> {
    let mut s = Session::<Menu>::new(NoConfig {}, 1, 60).unwrap();
    let (mut host, mut live, mut ui) = (WebInput::new(), LiveInput::new(map(), VIEWPORT), host());
    let mut touch = TouchQueue::new(CanvasMetrics::new([640., 360.], VIEWPORT));
    host.viewport(VIEWPORT);
    for step in trace() {
        match step {
            Step::Tap([x, y]) => {
                let at = [BrowserTouch {
                    id: 1,
                    client: [x / 2., y / 2.],
                }];
                touch.touch(TouchPhase::Start, &at, [0., 0.]);
                touch.touch(TouchPhase::End, &at, [0., 0.]);
                let mut events = Vec::new();
                touch.drain(&mut events);
                events.into_iter().for_each(|e| host.push(e));
            }
            Step::Key(_, code, down) => {
                host.key(code, down);
            }
        }
        let mut events = Vec::new();
        runtime::input::InputBackend::drain(&mut host, &mut events);
        live.ingest(&events);
        ui.ingest(&events, VIEWPORT);
        let mut inputs = live.sample(&DefaultResolver, &camera(), Space::Screen);
        ui.tick::<Menu>(s.state(), &mut inputs);
        s.step(&inputs);
    }
    s
}

/// The desktop window's path: device events into `RunnerInput`, one frame and one tick per step.
fn desktop() -> Session<Menu> {
    let mut s = Session::<Menu>::new(NoConfig {}, 1, 60).unwrap();
    let (mut input, mut ui) = (RunnerInput::new(map(), VIEWPORT), host());
    for step in trace() {
        match step {
            Step::Tap(px) => {
                for phase in [TouchPhase::Start, TouchPhase::End] {
                    input.push_device(DeviceEvent::Touch { id: 1, phase, px });
                }
            }
            Step::Key(code, _, down) => input.push_device(DeviceEvent::Key(code, down)),
        }
        input.begin_frame();
        ui.ingest(input.frame_events(), VIEWPORT);
        let mut inputs = input.take_tick_inputs(&camera(), Space::Screen);
        ui.tick::<Menu>(s.state(), &mut inputs);
        s.step(&inputs);
    }
    s
}

#[test]
fn web_build_resolves_like_desktop() {
    let (w, d) = (web(), desktop());
    let recorded = |s: &Session<Menu>| -> Vec<Option<UiAction>> {
        s.record().inputs.iter().map(|i| i.ui).collect()
    };
    let actions: Vec<UiAction> = recorded(&d).into_iter().flatten().collect();
    assert_eq!(
        actions,
        vec![
            UiAction::Activate(PLAY),
            UiAction::Focus(QUIT),
            UiAction::Activate(QUIT)
        ],
        "{:?}",
        recorded(&d)
    );
    assert_eq!(w.record().inputs, d.record().inputs);
    assert_eq!(w.hash(), d.hash());
    assert_eq!((d.state().played, d.state().quit), (1, 1));
}
