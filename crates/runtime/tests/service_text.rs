//! The store's prices reach the screen and nothing else: the runner fills in widgets and `DrawCtx`, and neither the
//! state, the recorded inputs nor a replay ever holds one.

use game::progress::DrawCtx;
use game::purchases::{self, Product, Purchases};
use game::save::MemoryStore;
use game::widget::{Anchor, Place};
use game::{
    ConfigError, DrawItem, DrawList, Fx, Game, Inputs, StateHasher, TickCtx, UiState, UiTree, View,
    WidgetId, WorldPos,
};
use runtime::launch::{LiveSession, MemoryProfile, ScriptedClock};
use runtime::runner_ui::RunnerUi;
use services::ServiceHost;
use store::{Listing, StoreAnswer, StoreBackend, StoreRequest, StoreService};

struct Kiosk;

#[derive(Clone, serde::Serialize)]
struct KioskState {
    store: Purchases,
    ui: UiState,
}

static PRODUCTS: [Product; 2] = [
    Product::unlock("full", "Full game", "").test_price("$4.99"),
    Product::unlock("more", "More levels", "").test_price("$1.99"),
];

impl Game for Kiosk {
    type Config = u32;
    type State = KioskState;
    const NAME: &'static str = "kiosk";
    const TICK_RATE: u32 = 10;

    fn init(_: &u32, _: u32) -> Result<KioskState, ConfigError> {
        Ok(KioskState {
            store: Purchases::default(),
            ui: UiState::default(),
        })
    }

    fn tick(state: &mut KioskState, inputs: &Inputs, _: &mut TickCtx) {
        state.store.update(inputs);
    }

    fn hash(state: &KioskState, h: &mut StateHasher) {
        state.store.hash_into(h);
    }

    fn draw(_: &KioskState, _: &mut DrawList) {}

    fn draw_with(_: &KioskState, ctx: &DrawCtx, out: &mut DrawList) {
        out.push(
            0,
            false,
            DrawItem::Text {
                pos: WorldPos::default(),
                text: ctx.price::<Kiosk>(1),
                font: game::text::FontId::DEFAULT,
                px: 24,
                color: game::Color::White,
                align: game::text::Align::Left,
                max_width: None,
                layer: 0,
            },
        );
    }

    fn view(_: &KioskState) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::from_int(9),
        }
    }

    fn ui(state: &KioskState, ui: &mut UiTree) {
        ui.begin(&state.ui);
        ui.screen(
            WidgetId::of("shop", 0),
            Place::screen(Anchor::Center),
            |n| {
                n.column(|n| {
                    n.label(purchases::title::<Kiosk>(0));
                    n.label(purchases::price::<Kiosk>(0));
                });
            },
        );
    }

    fn products() -> &'static [Product] {
        &PRODUCTS
    }
}

/// A store in another country, which lists its products once `open`.
struct Abroad {
    open: bool,
}

impl StoreBackend for Abroad {
    fn id(&self) -> String {
        "abroad".into()
    }

    fn begin(&mut self, _: StoreRequest) {}

    fn poll(&mut self) -> Option<StoreAnswer> {
        std::mem::take(&mut self.open).then(|| {
            let list = |(product, title, price): (&str, &str, &str)| Listing {
                product: product.into(),
                title: title.into(),
                price: price.into(),
            };
            let all = [
                ("full", "Hela spelet", "49 kr"),
                ("more", "Fler banor", "19 kr"),
            ];
            StoreAnswer::Products(all.map(list).into())
        })
    }
}

type Live = LiveSession<Kiosk, MemoryProfile, ScriptedClock>;

/// What a window shows after a few ticks: the widgets' texts, then the game's own drawing.
fn shown(store: Option<Abroad>) -> (Live, Vec<String>) {
    let mut live = Live::live(0.into(), 1, None, 4).unwrap();
    live.set_services(store.map(|store| {
        let mut host = ServiceHost::new();
        let slots = MemoryStore::default();
        host.add(Box::new(StoreService::new(
            "kiosk", &PRODUCTS, store, slots,
        )));
        host
    }));
    let host = ui::Host::new(ui::Theme::default(), None, ui::UiEnv::headless(), 10);
    let mut ui = RunnerUi::new(host, [1280, 720]);
    for _ in 0..4 {
        let mut inputs = Inputs::default();
        ui.tick_live(&mut live, &mut inputs);
        live.step(&inputs);
    }
    for _ in 0..10 {
        ui.frame::<Kiosk>(live.session().state(), 100);
    }
    let mut out = DrawList::default();
    ui.draw::<Kiosk>(live.session().state(), &mut out);
    let ctx = DrawCtx {
        services: live.service_text(),
        ..DrawCtx::plain()
    };
    Kiosk::draw_with(live.session().state(), &ctx, &mut out);
    let text = |(_, _, item): &(u32, bool, DrawItem)| match item {
        DrawItem::Text { text, .. } => Some(text.clone()),
        _ => None,
    };
    let texts = out.items().iter().filter_map(text).collect();
    (live, texts)
}

#[test]
fn the_players_own_prices_are_shown_and_never_recorded() {
    let (live, texts) = shown(Some(Abroad { open: true }));
    assert_eq!(texts, ["Hela spelet", "49 kr", "19 kr"]);
    let record = serde_json::to_string(&live.session().record()).unwrap();
    let state = live.session().state_json().unwrap().to_string();
    for text in [record, state] {
        assert!(!text.contains("49") && !text.contains("Hela"));
    }
}

#[test]
fn until_the_store_answers_there_is_a_title_and_no_price() {
    let (_, texts) = shown(Some(Abroad { open: false }));
    assert_eq!(texts, ["Full game", "...", "..."]);
}

#[test]
fn without_a_store_the_test_prices_are_shown() {
    let (_, texts) = shown(None);
    assert_eq!(texts, ["Full game", "$4.99", "$1.99"]);
}
