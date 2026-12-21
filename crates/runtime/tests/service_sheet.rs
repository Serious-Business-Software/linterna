//! While a service has a sheet up, the runner's UI draws it over the game, the game gets no input, and a choice made
//! with the keyboard, a pad or the pointer goes back to the service.

use game::purchases::{Product, Purchases};
use game::save::MemoryStore;
use game::{
    ConfigError, DrawItem, DrawList, Fx, Game, Inputs, PlayerInput, StateHasher, TickCtx, UiState,
    UiTree, View, WidgetId, WorldPos, buttons,
};
use runtime::input::{DeviceEvent, HostEvent, MouseButton};
use runtime::launch::{LiveSession, MemoryProfile, ScriptedClock};
use runtime::runner_ui::RunnerUi;
use services::ServiceHost;
use store::{StoreService, TestStore};

const VIEWPORT: [u32; 2] = [1280, 720];

/// Sells one unlock and counts the ticks on which a button was held; Action buys.
struct Kiosk;

#[derive(Clone, serde::Serialize)]
struct KioskState {
    store: Purchases,
    held: u32,
    ui: UiState,
}

static PRODUCTS: [Product; 1] = [Product::unlock("full", "Full game", "")];

impl Game for Kiosk {
    type Config = u32;
    type State = KioskState;
    const NAME: &'static str = "kiosk";
    const TICK_RATE: u32 = 10;

    fn init(_: &u32, _: u32) -> Result<KioskState, ConfigError> {
        Ok(KioskState {
            store: Purchases::default(),
            held: 0,
            ui: UiState::default(),
        })
    }

    fn tick(state: &mut KioskState, inputs: &Inputs, ctx: &mut TickCtx) {
        state.store.update(inputs);
        let held = inputs.players[0].buttons;
        state.held += u32::from(held != 0);
        if held & buttons::ACTION != 0 {
            state.store.buy(ctx, 0);
        }
    }

    fn hash(state: &KioskState, h: &mut StateHasher) {
        state.store.hash_into(h);
    }

    fn draw(_: &KioskState, _: &mut DrawList) {}

    fn view(_: &KioskState) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::from_int(9),
        }
    }

    fn ui(state: &KioskState, ui: &mut UiTree) {
        ui.begin(&state.ui);
        ui.screen(
            WidgetId::of("hud", 0),
            game::widget::Place::screen(game::widget::Anchor::TopLeft),
            |n| {
                n.label("Kiosk");
            },
        );
    }

    fn products() -> &'static [Product] {
        &PRODUCTS
    }
}

struct Window {
    live: LiveSession<Kiosk, MemoryProfile, ScriptedClock>,
    ui: RunnerUi,
    store: TestStore,
}

/// A window whose shop is open and whose player has just pressed Buy, still holding the button.
fn buying() -> Window {
    let store = TestStore::new();
    let service = StoreService::new("kiosk", &PRODUCTS, store.clone(), MemoryStore::default());
    let mut host = ServiceHost::new();
    host.add(Box::new(service));
    let mut live = LiveSession::live(0.into(), 1, None, 4).unwrap();
    live.set_services(Some(host));
    let theme = ui::Host::new(ui::Theme::default(), None, ui::UiEnv::headless(), 10);
    let mut window = Window {
        live,
        ui: RunnerUi::new(theme, VIEWPORT),
        store,
    };
    window.hold(0, 5);
    window.hold(buttons::ACTION, 3);
    window
}

impl Window {
    /// Ticks as a runner does, with player one holding `held`.
    fn hold(&mut self, held: u16, ticks: u32) {
        for _ in 0..ticks {
            let mut inputs = Inputs::default();
            inputs.players[0] = PlayerInput {
                axis: [0, 0],
                buttons: held,
            };
            self.ui.tick_live(&mut self.live, &mut inputs);
            self.live.step(&inputs);
        }
        // Long enough for whatever fades in or out.
        for _ in 0..10 {
            let state = self.live.session().state();
            self.ui.frame::<Kiosk>(state, 100);
        }
    }

    fn game(&self) -> &KioskState {
        self.live.session().state()
    }

    /// Every text on the screen and its place.
    fn texts(&mut self) -> Vec<(String, WorldPos)> {
        let mut out = DrawList::default();
        let state = self.live.session().state();
        self.ui.draw::<Kiosk>(state, &mut out);
        let items = out.items().iter();
        items
            .filter_map(|(_, _, item)| match item {
                DrawItem::Text { text, pos, .. } => Some((text.clone(), *pos)),
                _ => None,
            })
            .collect()
    }

    fn shows(&mut self, text: &str) -> bool {
        self.texts().iter().any(|(t, _)| t.contains(text))
    }
}

#[test]
fn the_sheet_is_drawn_over_the_game_and_keeps_its_input() {
    let mut window = buying();
    assert!(window.shows("Pretend store") && window.shows("Leave pending"));
    let held = window.game().held;
    window.hold(buttons::RUN, 5);
    assert_eq!(window.game().held, held, "the game hears no button");
    assert!(window.game().store.busy());
}

#[test]
fn the_press_that_opened_the_sheet_does_not_answer_it() {
    let mut window = buying();
    window.hold(buttons::ACTION, 5);
    assert!(window.store.asking().is_some());
    window.hold(0, 1);
    window.hold(buttons::ACTION, 1);
    assert_eq!(window.store.asking(), None);
    let held = window.game().held;
    window.hold(buttons::ACTION, 5);
    assert!(window.game().store.owns(0));
    assert_eq!(
        window.game().held,
        held,
        "nor does the answer reach the game"
    );
    window.hold(0, 1);
    window.hold(buttons::RUN, 1);
    assert_eq!(window.game().held, held + 1, "then the game plays on");
    assert!(!window.shows("Pretend store") && window.shows("Kiosk"));
}

#[test]
fn a_click_answers_the_sheet() {
    let mut window = buying();
    window.hold(0, 2);
    let texts = window.texts();
    let (_, at) = texts.iter().find(|(text, _)| text == "Cancel").unwrap();
    let px = at.local.map(|v| v.raw() as f32 / 65536.0 + 4.0);
    for down in [true, false] {
        let press = HostEvent::Device(DeviceEvent::MouseButton(MouseButton::Left, down));
        let point = HostEvent::Device(DeviceEvent::Pointer(px));
        window.ui.ingest(&[point, press], VIEWPORT);
        window.hold(0, 1);
    }
    window.hold(0, 4);
    assert_eq!(window.store.asking(), None);
    assert!(!window.game().store.busy() && !window.game().store.owns(0));
}

#[test]
fn a_screen_reader_reads_the_sheet() {
    let mut window = buying();
    let state = window.live.session().state();
    let tree = format!("{:?}", window.ui.a11y_tree::<Kiosk>(state, &[]));
    assert!(tree.contains("Pretend store") && tree.contains("Leave pending"));
    assert!(!tree.contains("Kiosk"));
}
