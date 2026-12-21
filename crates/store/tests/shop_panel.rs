//! The ready-made shop: what is sold, what it costs and how often, what is owned, and the buttons stores require. It
//! is a part of the game's own widgets, so the game places it and passes its events on.

use game::purchases::{self, Outcome, Period, Product, Purchases};
use game::widget::{Anchor, Place, UiEvent, Widget};
use game::{
    ConfigError, DrawList, Event, Fx, Game, Inputs, Signal, SignalKind, StateHasher, TickCtx,
    UiState, UiTree, View, WidgetId, WorldPos,
};
use store::ui::{MANAGE, RESTORE, Words, buy, handle, panel, panel_with};

static PRODUCTS: [Product; 4] = [
    Product::unlock("full", "Full game", "Every level."),
    Product::consumable("gems", "Gems", "For the shop."),
    Product::subscription("club", "club", Period::Year, "Club", "New levels."),
    Product::unlock("old", "Old hat", "").retired(),
];

struct Shop;

impl Game for Shop {
    type Config = ();
    type State = Purchases;
    const NAME: &'static str = "shop";
    const TICK_RATE: u32 = 60;
    const LAUNCH_CONTEXT: bool = true;

    fn init(_: &(), _: u32) -> Result<Purchases, ConfigError> {
        Ok(Purchases::default())
    }
    fn tick(_: &mut Purchases, _: &Inputs, _: &mut TickCtx) {}
    fn hash(_: &Purchases, _: &mut StateHasher) {}
    fn draw(_: &Purchases, _: &mut DrawList) {}
    fn view(_: &Purchases) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::from_int(9),
        }
    }
    fn ui(state: &Purchases, ui: &mut UiTree) {
        ui.begin(&UiState::default());
        ui.screen(
            WidgetId::of("shop", 0),
            Place::screen(Anchor::Center),
            |n| {
                panel::<Shop>(n, state);
            },
        );
    }
    fn products() -> &'static [Product] {
        &PRODUCTS
    }
}

fn told(signals: &[(SignalKind, u32, i64)]) -> Purchases {
    let mut store = Purchases::default();
    for &(kind, id, value) in signals {
        store.update(&Inputs {
            signal: Some(Signal { kind, id, value }),
            ..Inputs::default()
        });
    }
    store
}

fn open(more: &[(SignalKind, u32, i64)]) -> Purchases {
    told(&[&[(purchases::STATUS, 0, 1)], more].concat())
}

fn enabled(store: &Purchases, id: WidgetId) -> Option<bool> {
    UiTree::of::<Shop>(store)
        .get(id)
        .map(|w: &Widget| w.enabled)
}

fn press(store: &mut Purchases, id: WidgetId) -> (bool, Vec<Event>) {
    let mut ctx = TickCtx::new(0, 0);
    let ours = handle(store, &UiEvent::Activated(id), &mut ctx);
    (ours, ctx.events().to_vec())
}

#[test]
fn it_shows_what_is_sold_with_the_stores_price_and_the_period() {
    let shown = UiTree::of::<Shop>(&open(&[])).describe();
    for text in [
        "Every level.",
        "For the shop.",
        "New levels.",
        "every year",
        "until you cancel",
    ] {
        assert!(shown.contains(text), "{text} is not in\n{shown}");
    }
    for product in 0..3 {
        assert!(shown.contains(&format!("service:store.price[{product}]")));
        assert!(shown.contains(&format!("service:store.title[{product}]")));
    }
    assert!(!shown.contains("store.title[3]"), "it is no longer sold");
}

#[test]
fn restore_is_always_there_and_every_button_has_a_name_of_its_own() {
    for store in [
        Purchases::default(),
        open(&[]),
        told(&[(purchases::STATUS, 0, 2)]),
    ] {
        assert!(enabled(&store, RESTORE).is_some());
    }
    let tree = UiTree::of::<Shop>(&open(&[]));
    let name = |id| format!("{:?}", tree.get(id).unwrap().a11y_name);
    assert!(name(buy(0)).contains("Buy Full game"));
    assert!(name(buy(2)).contains("Subscribe to Club"));
}

#[test]
fn buying_is_possible_only_while_the_shop_is_open_and_idle() {
    let [starting, away] = [told(&[]), told(&[(purchases::STATUS, 0, 2)])];
    let busy = open(&[(purchases::BUSY, 0, 2)]);
    for store in [&starting, &away, &busy] {
        assert_eq!(enabled(store, buy(0)), Some(false));
        assert_eq!(enabled(store, RESTORE), Some(false));
    }
    assert_eq!(enabled(&open(&[]), buy(0)), Some(true));
    let says = |store, text| UiTree::of::<Shop>(store).describe().contains(text);
    assert!(says(&away, "not available") && !says(&starting, "not available"));
}

#[test]
fn what_is_owned_is_not_sold_again_but_a_consumable_is() {
    let store = open(&[(purchases::OWNED, 0, 0b101), (purchases::BALANCE, 1, 7)]);
    assert_eq!(enabled(&store, buy(0)), Some(false));
    assert_eq!(enabled(&store, buy(1)), Some(true));
    assert_eq!(enabled(&store, buy(2)), Some(false));
    let shown = UiTree::of::<Shop>(&store).describe();
    assert!(shown.contains("Owned") && shown.contains("Active") && shown.contains("You have 7"));
    assert!(shown.contains("only on this device"));
}

#[test]
fn its_buttons_ask_the_store() {
    let ask = |kind, id| vec![Event { kind, id, value: 0 }];
    let shop = || open(&[(purchases::OWNED, 0, 0b100)]);
    assert_eq!(press(&mut shop(), buy(1)), (true, ask(purchases::BUY, 1)));
    assert_eq!(
        press(&mut shop(), RESTORE),
        (true, ask(purchases::RESTORE, 0))
    );
    assert_eq!(
        press(&mut shop(), MANAGE),
        (true, ask(purchases::MANAGE, 0))
    );
    let other = WidgetId::of("menu.play", 0);
    assert_eq!(
        press(&mut shop(), other),
        (false, vec![]),
        "the game's own button"
    );
}

#[test]
fn a_game_can_use_its_own_words() {
    let words = Words {
        restore: game::widget::t("shop.restore"),
        ..Words::default()
    };
    let mut tree = UiTree::default();
    tree.begin(&UiState::default());
    tree.screen(
        WidgetId::of("shop", 0),
        Place::screen(Anchor::Center),
        |n| {
            panel_with::<Shop>(n, &open(&[]), &words);
        },
    );
    assert!(tree.describe().contains("t:shop.restore"));
}

#[test]
fn an_outcome_has_words_unless_nothing_needs_saying() {
    let words = Words::default();
    assert!(words.outcome(Outcome::Pending).is_some());
    assert!(words.outcome(Outcome::NothingToRestore).is_some());
    assert_eq!(words.outcome(Outcome::Cancelled), None);
}
