//! `linterna::play(..).store(backend)` sells a game's products through a store, `.service(..)` adds any other
//! integration, and both reach the window as one set of services.

use linterna::prelude::*;
use linterna::services::{Service, ServiceHost, Signal, SignalKind};
use linterna::store::{Outcome, Product, Purchases, TestStore};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

struct Kiosk;

static PRODUCTS: [Product; 1] = [Product::unlock("full", "Full game", "Every level.")];

impl Game for Kiosk {
    type Config = ();
    type State = Purchases;
    const NAME: &'static str = "kiosk";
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

/// Plays `ticks` ticks as a window would, holding Action on the first one after the shop opens.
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

fn folder(test: &str) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("linterna-{test}-{}-{n}", std::process::id()))
}

#[test]
fn a_game_sells_through_the_store_it_was_given() {
    let mut play_ = linterna::play::<Kiosk>(())
        .progress_saves(None)
        .store(TestStore::new().answering(Outcome::Purchased));
    assert!(play_.has_store());
    let mut services = play_.take_services().unwrap();
    assert!(services.has("store"));
    assert!(play(&mut services, 20).owns(0));
}

#[test]
fn what_was_bought_is_kept_beside_the_games_other_records() {
    let dir = folder("play-store");
    let builder = |store: TestStore| {
        linterna::play::<Kiosk>(())
            .progress_saves(Some(dir.clone()))
            .store(store)
    };
    let store = TestStore::new().answering(Outcome::Purchased);
    let mut services = builder(store).take_services().unwrap();
    assert!(play(&mut services, 20).owns(0));
    assert!(dir.join("linterna-store-kiosk.json").exists());

    let offline = TestStore::new();
    offline.offline(true);
    let mut services = builder(offline).take_services().unwrap();
    let state = play(&mut services, 20);
    assert!(state.owns(0) && !state.open());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_game_without_a_store_or_services_has_none() {
    let mut play = linterna::play::<Kiosk>(());
    assert!(!play.has_store());
    assert!(play.take_services().is_none());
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
    let mut services = linterna::play::<Kiosk>(())
        .service(Echo(0))
        .take_services()
        .unwrap();
    let ask = Event {
        kind: "ask.echo",
        id: 0,
        value: 0,
    };
    services.events(&[ask], 0);
    assert_eq!(services.next(0).unwrap().value, 1);
}

#[test]
fn the_device_has_a_pretend_store_in_a_debug_build() {
    let mut services = linterna::play::<Kiosk>(())
        .progress_saves(None)
        .store(linterna::store::pretend(
            None::<linterna::saves::MemoryStore>,
            "kiosk",
        ))
        .take_services()
        .unwrap();
    assert!(play(&mut services, 20).busy());
    assert_eq!(services.sheet().unwrap().title, "Pretend store");
}
