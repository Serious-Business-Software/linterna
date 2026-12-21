//! A registered browser game sells through the store its entry names and asks any other service it adds: what the
//! player bought is kept in the page's storage, beside the game's saves.

use fixed::Fx;
use game::purchases::{Outcome, Product, Purchases};
use game::session::Session;
use game::{
    ConfigError, DrawList, Event, Game, Inputs, Signal, SignalKind, StateHasher, TickCtx, View,
    WorldPos, buttons,
};
use services::{Service, ServiceHost};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use store::{StoreBackend, TestStore};
use web::GameEntry;
use web::settings::Storage;

struct Kiosk;

static PRODUCTS: [Product; 1] = [Product::unlock("full", "Full game", "Every level.")];

impl Game for Kiosk {
    type Config = ();
    type State = Purchases;
    const NAME: &'static str = "web-kiosk";
    const TICK_RATE: u32 = 60;

    fn init(_: &(), _: u32) -> Result<Purchases, ConfigError> {
        Ok(Purchases::default())
    }

    fn tick(state: &mut Purchases, inputs: &Inputs, ctx: &mut TickCtx) {
        state.update(inputs);
        if inputs.players[0].buttons & buttons::ACTION != 0 {
            state.buy(ctx, 0);
        }
    }

    fn hash(state: &Purchases, h: &mut StateHasher) {
        state.hash_into(h);
    }

    fn draw(_: &Purchases, _: &mut DrawList) {}

    fn view(_: &Purchases) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::from_int(9),
        }
    }

    fn products() -> &'static [Product] {
        &PRODUCTS
    }
}

/// The page's storage, shared by every host made on it.
#[derive(Clone, Default)]
struct Page(Arc<Mutex<BTreeMap<String, String>>>);

impl Storage for Page {
    fn get(&self, key: &str) -> Result<Option<String>, String> {
        Ok(self.0.lock().unwrap().get(key).cloned())
    }

    fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        self.0.lock().unwrap().insert(key.into(), value.into());
        Ok(())
    }
}

/// Plays `ticks` ticks as the page would, buying as soon as the shop opens.
fn play(services: &mut ServiceHost, ticks: u32) -> Purchases {
    let mut session = Session::<Kiosk>::new((), 1, 60).unwrap();
    services.restarted();
    for _ in 0..ticks {
        let mut inputs = Inputs {
            signal: services.next(1_000_000),
            ..Inputs::default()
        };
        if session.state().open() && !session.state().owns(0) {
            inputs.players[0].buttons = buttons::ACTION;
        }
        session.step(&inputs);
        services.events(session.events(), 1_000_000);
    }
    session.state().clone()
}

fn generous() -> Box<dyn StoreBackend> {
    Box::new(TestStore::new().answering(Outcome::Purchased))
}

fn offline() -> Box<dyn StoreBackend> {
    let store = TestStore::new();
    store.offline(true);
    Box::new(store)
}

fn kiosk() -> GameEntry {
    GameEntry::new::<Kiosk>("web-kiosk", "null")
}

#[test]
fn what_was_bought_stays_in_the_pages_storage() {
    let page = Page::default();
    let shop = kiosk().store(generous).own_services();
    let mut services = shop.host::<Kiosk, _>(page.clone()).unwrap().unwrap();
    assert!(play(&mut services, 20).owns(0));
    let keys: Vec<String> = page.0.lock().unwrap().keys().cloned().collect();
    assert_eq!(keys, ["linterna.save.web-kiosk.linterna-store-web-kiosk"]);

    let shop = kiosk().store(offline).own_services();
    let mut services = shop.host::<Kiosk, _>(page).unwrap().unwrap();
    let state = play(&mut services, 20);
    assert!(state.owns(0) && !state.open());
}

#[test]
fn a_game_with_products_and_no_store_hears_that_it_is_closed() {
    let shop = kiosk().own_services();
    let mut services = shop
        .host::<Kiosk, _>(Page::default())
        .unwrap()
        .expect("it sells something");
    let state = play(&mut services, 20);
    assert!(state.ready() && !state.open() && !state.owns(0));
}

#[test]
fn a_game_that_sells_and_asks_nothing_has_no_services() {
    let entry = GameEntry::new::<pong::Pong>("pong-quiet", include_str!("../../pong/pong.json"));
    let none = entry.own_services().host::<pong::Pong, _>(Page::default());
    assert!(none.unwrap().is_none());
}

/// Answers every request with the news that it was heard.
struct Echo(u32);

impl Service for Echo {
    fn name(&self) -> &'static str {
        "echo"
    }

    fn handle(&mut self, _: &Event, _: u64) {
        self.0 += 1;
    }

    fn poll(&mut self, _: u64) -> Option<Signal> {
        self.0 = self.0.checked_sub(1)?;
        Some(Signal {
            kind: SignalKind::once("echo.heard"),
            id: 0,
            value: 1,
        })
    }
}

#[test]
fn any_other_integration_is_a_service() {
    let entry = kiosk().services(|| vec![Box::new(Echo(0))]);
    let made = entry.own_services().host::<Kiosk, _>(Page::default());
    let mut services = made.unwrap().unwrap();
    let ask = Event {
        kind: "ask.echo",
        id: 0,
        value: 0,
    };
    services.events(&[ask], 0);
    let heard = |s: &Signal| s.kind == SignalKind::once("echo.heard");
    assert!((0..20).filter_map(|_| services.next(0)).any(|s| heard(&s)));
}

#[test]
fn the_page_has_a_pretend_store_in_a_debug_build() {
    let shop = kiosk()
        .store(web::services::pretend::<Kiosk>)
        .own_services();
    let mut services = shop.host::<Kiosk, _>(Page::default()).unwrap().unwrap();
    assert!(play(&mut services, 20).busy());
    assert_eq!(services.sheet().unwrap().title, "Pretend store");
}
