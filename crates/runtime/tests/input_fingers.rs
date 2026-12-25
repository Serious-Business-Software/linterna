//! `TouchMode::Fingers` as a runner plays it (PH-8): the first finger is also the pointer, and a tap reaches a widget
//! or the game's fingers, never both.

#[allow(dead_code)]
mod input_resolver;

use game::platform::TouchMode;
use game::purchases::{Product, Purchases};
use game::save::MemoryStore;
use game::widget::{Anchor, Place, Size};
use game::{
    ConfigError, Finger, Fx, Game, Inputs, StateHasher, TickCtx, UiAction, UiState, UiTree,
    WidgetId, buttons, mouse_buttons,
};
use input_resolver::manifest;
use render::present::Camera;
use runtime::input::{
    ActionMap, DefaultResolver, DeviceEvent, HostEvent, LiveInput, TouchPhase, TouchPointer,
};
use runtime::launch::{LiveSession, MemoryProfile, ScriptedClock};
use runtime::runner_ui::RunnerUi;
use services::ServiceHost;
use store::{StoreService, TestStore};

const VIEWPORT: [u32; 2] = [1280, 720];
/// On the button, and clear of it.
const BUTTON: [f32; 2] = [100.0, 60.0];
const FIELD: [f32; 2] = [1000.0, 600.0];
const JUMP: WidgetId = WidgetId::of("jump", 0);

/// A game with one button in the top left corner, which sells one thing when Action is pressed.
struct Pad;

#[derive(Clone, serde::Serialize)]
struct PadState {
    store: Purchases,
    ui: UiState,
}

static PRODUCTS: [Product; 1] = [Product::unlock("full", "Full game", "")];

impl Game for Pad {
    type Config = ();
    type State = PadState;
    const NAME: &'static str = "pad";
    const TICK_RATE: u32 = 60;
    const TOUCH: TouchMode = TouchMode::Fingers;

    fn init(_: &(), _: u32) -> Result<PadState, ConfigError> {
        Ok(PadState {
            store: Purchases::default(),
            ui: UiState::default(),
        })
    }

    fn tick(state: &mut PadState, inputs: &Inputs, ctx: &mut TickCtx) {
        state.store.update(inputs);
        if inputs.players[0].buttons & buttons::ACTION != 0 {
            state.store.buy(ctx, 0);
        }
    }

    fn hash(state: &PadState, h: &mut StateHasher) {
        state.store.hash_into(h);
    }

    fn mouse_space(_: &PadState) -> game::Space {
        game::Space::Screen
    }

    fn ui(state: &PadState, ui: &mut UiTree) {
        ui.begin(&state.ui);
        ui.screen(
            WidgetId::of("hud", 0),
            Place::screen(Anchor::TopLeft),
            |n| {
                n.button(JUMP, "Jump")
                    .width(Size::Px(300))
                    .height(Size::Px(200));
            },
        );
    }

    fn products() -> &'static [Product] {
        &PRODUCTS
    }
}

/// The parts of a runner that touches go through.
struct Phone {
    pointer: TouchPointer,
    input: LiveInput,
    ui: RunnerUi,
    live: LiveSession<Pad, MemoryProfile, ScriptedClock>,
    store: TestStore,
}

impl Phone {
    fn new() -> Phone {
        let store = TestStore::new();
        let service = StoreService::new("pad", &PRODUCTS, store.clone(), MemoryStore::default());
        let mut host = ServiceHost::new();
        host.add(Box::new(service));
        let mut live = LiveSession::live(serde_json::Value::Null, 1, None, 4).unwrap();
        live.set_services(Some(host));
        let theme = ui::Host::new(ui::Theme::default(), None, ui::UiEnv::headless(), 60);
        Phone {
            pointer: TouchPointer::with_fingers(),
            input: LiveInput::new(
                ActionMap::from_profile(&manifest(), &Default::default()).unwrap(),
                VIEWPORT,
            ),
            ui: RunnerUi::new(theme, VIEWPORT),
            live,
            store,
        }
    }

    fn down(&mut self, id: u64, at: [f32; 2]) {
        self.pointer.contact(id, TouchPhase::Start, at);
    }

    fn up(&mut self, id: u64, at: [f32; 2]) {
        self.pointer.contact(id, TouchPhase::End, at);
    }

    fn tap(&mut self, id: u64, at: [f32; 2]) {
        self.down(id, at);
        self.up(id, at);
    }

    /// The start of a frame: what the touches made of it reaches the input and the UI.
    fn frame(&mut self) {
        let mut events = Vec::new();
        self.pointer.drain(&mut events);
        let events: Vec<HostEvent> = events.into_iter().map(HostEvent::Device).collect();
        self.input.ingest(&events);
        self.ui.ingest(&events, VIEWPORT);
    }

    /// One tick, with player one holding `held`.
    fn tick_holding(&mut self, held: u16) -> Inputs {
        let camera = Camera::follow(fixed::WorldPos::default(), 10.0, 16.0 / 9.0);
        let mut inputs = self
            .input
            .sample(&DefaultResolver, &camera, game::Space::Screen);
        // The bindings make a click Action too, which this game would buy with.
        inputs.players[0].buttons = held;
        self.ui.tick_live(&mut self.live, &mut inputs);
        inputs.fingers = self.ui.fingers(&mut self.pointer);
        self.live.step(&inputs);
        inputs
    }

    fn tick(&mut self) -> Inputs {
        self.tick_holding(0)
    }

    fn frame_tick(&mut self) -> Inputs {
        self.frame();
        self.tick()
    }
}

fn places(inputs: &Inputs) -> Vec<usize> {
    let held = |place: &usize| inputs.fingers[*place].is_some();
    (0..5).filter(held).collect()
}

fn clicks(inputs: &Inputs) -> bool {
    let buttons = inputs.mouse.map_or(0, |mouse| mouse.buttons);
    buttons & mouse_buttons::LEFT != 0
}

#[test]
fn the_first_finger_is_the_pointer_and_every_finger_has_a_place() {
    let mut phone = Phone::new();
    phone.down(4, FIELD);
    phone.down(5, [640.0, 360.0]);
    let inputs = phone.frame_tick();
    assert!(clicks(&inputs));
    let at = inputs.mouse.unwrap().pos;
    let want = fixed::WorldPos::from_units(Fx::from_int(1000), Fx::from_int(600));
    assert_eq!(at, want);
    let finger = |x, y| Some(Finger { pos: [x, y] });
    let want = [finger(1000, 600), finger(640, 360), None, None, None];
    assert_eq!(inputs.fingers, want);
    phone.up(4, FIELD);
    let inputs = phone.frame_tick();
    assert!(!clicks(&inputs));
    assert_eq!(places(&inputs), [1]);
}

#[test]
fn positions_follow_the_letterbox() {
    let mut phone = Phone::new();
    phone
        .ui
        .ingest(&[HostEvent::Viewport([2560, 1640])], [2560, 1640]);
    // The picture is 2560 by 1440 with a bar of 100 above and below it.
    phone.down(1, [1280.0, 100.0 + 720.0]);
    phone.down(2, [0.0, 0.0]);
    let _ = phone.ui.fingers(&mut phone.pointer);
    let mut out = Vec::new();
    phone.pointer.drain(&mut out);
    let fingers = phone.ui.fingers(&mut phone.pointer);
    assert_eq!(fingers[0], Some(Finger { pos: [640, 360] }));
    assert_eq!(fingers[1], Some(Finger { pos: [0, -50] }), "in the bar");
}

#[test]
fn a_finger_on_a_widget_presses_it_and_is_not_the_games() {
    let mut phone = Phone::new();
    phone.down(1, BUTTON);
    phone.down(2, FIELD);
    let inputs = phone.frame_tick();
    assert_eq!(places(&inputs), [1]);
    assert!(!clicks(&inputs));
    // It stays the widget's when it slides off, until it lifts.
    phone.pointer.contact(1, TouchPhase::Move, FIELD);
    assert_eq!(places(&phone.frame_tick()), [1]);
    phone.pointer.contact(1, TouchPhase::Move, BUTTON);
    phone.up(1, BUTTON);
    let inputs = phone.frame_tick();
    assert_eq!(inputs.ui, Some(UiAction::Activate(JUMP)));
    assert_eq!(places(&inputs), [1]);
    phone.down(1, FIELD);
    assert_eq!(places(&phone.frame_tick()), [0, 1]);
}

#[test]
fn only_the_first_finger_presses_a_widget() {
    let mut phone = Phone::new();
    phone.down(1, FIELD);
    phone.down(2, BUTTON);
    assert_eq!(places(&phone.frame_tick()), [0, 1]);
    phone.up(2, BUTTON);
    let inputs = phone.frame_tick();
    assert_eq!((inputs.ui, places(&inputs)), (None, vec![0]));
}

#[test]
fn a_tap_between_two_ticks_reaches_the_widget_alone() {
    let mut phone = Phone::new();
    phone.tap(1, BUTTON);
    // Three frames pass before a tick is due.
    for _ in 0..3 {
        phone.frame();
    }
    let first = phone.tick();
    assert!(!clicks(&first) && places(&first).is_empty());
    let second = phone.frame_tick();
    assert_eq!(second.ui, Some(UiAction::Activate(JUMP)));
    assert!(!clicks(&second) && places(&second).is_empty());
}

#[test]
fn a_tap_between_two_ticks_reaches_the_game_once() {
    let mut phone = Phone::new();
    phone.tap(1, FIELD);
    for _ in 0..3 {
        phone.frame();
    }
    let first = phone.tick();
    assert!(clicks(&first));
    assert_eq!(places(&first), [0]);
    let second = phone.frame_tick();
    assert!(!clicks(&second) && places(&second).is_empty());
}

#[test]
fn two_ticks_in_a_frame_both_have_the_finger() {
    let mut phone = Phone::new();
    phone.tap(1, FIELD);
    phone.frame();
    assert_eq!(places(&phone.tick()), [0]);
    assert!(places(&phone.tick()).is_empty(), "the tap was for one tick");
    phone.frame_tick();
    phone.down(1, FIELD);
    phone.frame();
    phone.frame();
    assert_eq!(places(&phone.tick()), [0]);
    assert_eq!(places(&phone.tick()), [0]);
}

#[test]
fn quick_taps_on_a_widget_and_the_field_go_one_to_each() {
    let mut phone = Phone::new();
    phone.tap(0, BUTTON);
    phone.tap(0, FIELD);
    phone.tap(0, BUTTON);
    let (mut actions, mut landings) = (0, 0);
    let mut before = Vec::new();
    for _ in 0..12 {
        let inputs = phone.frame_tick();
        actions += u32::from(inputs.ui.is_some());
        let now = places(&inputs);
        landings += now.iter().filter(|&p| !before.contains(p)).count();
        before = now;
    }
    assert_eq!((actions, landings), (2, 1));
}

#[test]
fn letting_go_of_everything_empties_every_place_until_the_fingers_lift() {
    let mut phone = Phone::new();
    phone.down(1, FIELD);
    phone.down(2, BUTTON);
    assert_eq!(places(&phone.frame_tick()), [0, 1]);
    phone.pointer.release_all();
    for id in [1, 2] {
        phone.pointer.contact(id, TouchPhase::Move, FIELD);
    }
    let inputs = phone.frame_tick();
    assert!(!clicks(&inputs) && places(&inputs).is_empty());
    phone.up(1, FIELD);
    phone.up(2, FIELD);
    phone.down(1, FIELD);
    assert_eq!(places(&phone.frame_tick()), [0]);
}

#[test]
fn a_canceled_touch_lets_go_of_every_finger() {
    let mut phone = Phone::new();
    phone.down(1, FIELD);
    phone.down(2, BUTTON);
    phone.frame_tick();
    phone.pointer.contact(2, TouchPhase::Cancel, BUTTON);
    let inputs = phone.frame_tick();
    assert!(!clicks(&inputs) && places(&inputs).is_empty());
    phone.up(1, FIELD);
    phone.down(1, FIELD);
    assert_eq!(places(&phone.frame_tick()), [0]);
}

#[test]
fn a_tap_no_tick_has_seen_is_forgotten_when_everything_is_let_go() {
    let mut phone = Phone::new();
    phone.tap(1, BUTTON);
    phone.pointer.release_all();
    for _ in 0..4 {
        let inputs = phone.frame_tick();
        assert_eq!(inputs.ui, None);
        assert!(!clicks(&inputs) && places(&inputs).is_empty());
    }
}

#[test]
fn a_sheet_takes_the_fingers_and_one_still_down_stays_out() {
    let mut phone = Phone::new();
    // The store has its products by then.
    for _ in 0..5 {
        phone.frame_tick();
    }
    phone.down(1, FIELD);
    phone.down(2, [900.0, 500.0]);
    assert_eq!(places(&phone.frame_tick()), [0, 1]);
    phone.frame();
    phone.tick_holding(buttons::ACTION);
    for _ in 0..3 {
        assert!(places(&phone.frame_tick()).is_empty());
    }
    assert!(phone.store.asking().is_some());
    phone.up(1, FIELD);
    phone.frame_tick();
    phone.frame_tick();
    phone.frame();
    phone.tick_holding(buttons::ACTION);
    for _ in 0..3 {
        phone.frame_tick();
    }
    assert!(phone.store.asking().is_none(), "the sheet was answered");
    assert!(
        places(&phone.frame_tick()).is_empty(),
        "finger 2 is still down"
    );
    phone.up(2, FIELD);
    phone.down(2, FIELD);
    assert_eq!(places(&phone.frame_tick()), [0]);
}

#[test]
fn the_other_touch_modes_have_no_fingers_and_release_as_before() {
    let mut phone = Phone::new();
    phone.pointer = TouchPointer::default();
    phone.tap(1, FIELD);
    let mut events = Vec::new();
    phone.pointer.drain(&mut events);
    assert_eq!(events.len(), 2);
    phone.pointer.drain(&mut events);
    assert_eq!(events.len(), 4, "the release waits for a frame, not a tick");
    assert_eq!(phone.ui.fingers(&mut phone.pointer), [None; 5]);
    let left = DeviceEvent::PointerLeft;
    assert!(!events.contains(&left));
}
