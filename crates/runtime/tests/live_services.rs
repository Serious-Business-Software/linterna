//! A live session carries its game's requests to the host's services and their answers into its inputs, one a tick;
//! a session that starts, loads or jumps hears everything again; and playback has no services at all.

use game::purchases::{self, Outcome, Product, Purchases};
use game::save::MemoryStore;
use game::session::Session;
use game::{
    ConfigError, DrawList, Fx, Game, Inputs, Signal, StateHasher, TickCtx, View, WorldPos, buttons,
};
use runtime::launch::{LiveSession, MemoryProfile, ScriptedClock};
use runtime::services::services_for;
use services::ServiceHost;
use store::{StoreService, TestStore};

/// Sells one unlock; Action buys it.
struct Kiosk;

static PRODUCTS: [Product; 1] = [Product::unlock("full", "Full game", "")];

impl Game for Kiosk {
    type Config = u32;
    type State = Purchases;
    const NAME: &'static str = "kiosk";
    const TICK_RATE: u32 = 10;

    fn init(_: &u32, _: u32) -> Result<Purchases, ConfigError> {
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

type Live = LiveSession<Kiosk, MemoryProfile, ScriptedClock>;

fn live(services: Option<ServiceHost>) -> Live {
    let mut live = Live::live(0.into(), 1, None, 4).unwrap();
    live.set_services(services_for::<Kiosk>(services).unwrap());
    live
}

fn pretend_store() -> (TestStore, ServiceHost) {
    let store = TestStore::new().answering(Outcome::Purchased);
    let service = StoreService::new("kiosk", &PRODUCTS, store.clone(), MemoryStore::default());
    let mut host = ServiceHost::new();
    host.add(Box::new(service));
    (store, host)
}

fn idle(live: &mut Live, ticks: u32) {
    for _ in 0..ticks {
        live.step(&Inputs::default());
    }
}

fn buy(live: &mut Live) {
    let mut press = Inputs::default();
    press.players[0].buttons = buttons::ACTION;
    live.step(&press);
}

fn shop(live: &Live) -> &Purchases {
    live.session().state()
}

#[test]
fn a_purchase_goes_out_and_comes_back_and_the_recording_replays() {
    let mut live = live(Some(pretend_store().1));
    idle(&mut live, 5);
    assert!(shop(&live).open());
    buy(&mut live);
    idle(&mut live, 4);
    assert!(shop(&live).owns(0));

    let record = live.session().record();
    let mut again = Session::<Kiosk>::new(0, 1, 4).unwrap();
    record
        .inputs
        .iter()
        .for_each(|i| drop(again.step(i).to_hex()));
    assert_eq!(again.hash(), live.session().hash());
}

#[test]
fn a_loaded_save_is_told_what_is_owned_today() {
    let mut live = live(Some(pretend_store().1));
    idle(&mut live, 5);
    let before = live.session().clone();
    buy(&mut live);
    idle(&mut live, 4);
    live.load(before).unwrap();
    assert!(shop(&live).ready() && !shop(&live).owns(0));
    idle(&mut live, 1);
    assert!(!shop(&live).ready(), "until everything was said again");
    idle(&mut live, 4);
    assert!(shop(&live).open() && shop(&live).owns(0));
}

#[test]
fn going_back_in_time_and_a_new_config_keep_what_is_owned() {
    let mut live = live(Some(pretend_store().1));
    idle(&mut live, 5);
    let early = live.session().tick_index();
    buy(&mut live);
    idle(&mut live, 4);
    live.seek(early).unwrap();
    assert!(!shop(&live).owns(0));
    idle(&mut live, 5);
    assert!(shop(&live).open() && shop(&live).owns(0));
    live.replace_config(1.into()).unwrap();
    assert!(!shop(&live).owns(0));
    idle(&mut live, 5);
    assert!(shop(&live).open() && shop(&live).owns(0));
}

#[test]
fn a_refund_made_while_the_app_was_away_is_heard_when_it_returns() {
    let (store, host) = pretend_store();
    let mut live = live(Some(host));
    idle(&mut live, 5);
    buy(&mut live);
    idle(&mut live, 4);
    store.expire("full");
    live.backgrounded();
    live.foregrounded(1);
    idle(&mut live, 3);
    assert!(!shop(&live).owns(0));
}

#[test]
fn a_game_that_sells_things_always_hears_from_a_store() {
    let mut live = live(None);
    idle(&mut live, 5);
    assert!(shop(&live).ready() && !shop(&live).open());
    let problems = live.take_service_problems();
    assert!(problems[0].starts_with("store: "), "{problems:?}");
}

#[test]
fn a_signal_that_is_already_in_the_inputs_is_kept() {
    let mut live = live(Some(pretend_store().1));
    let told = Inputs {
        signal: Some(Signal {
            kind: purchases::BALANCE,
            id: 7,
            value: 3,
        }),
        ..Inputs::default()
    };
    live.step(&told);
    assert_eq!(shop(&live).balance(7), 3);
    idle(&mut live, 5);
    assert!(shop(&live).open(), "and nothing the services said is lost");
}

#[test]
fn playback_has_no_services() {
    let (store, host) = pretend_store();
    let mut live = Live::playback(Session::new(0, 1, 4).unwrap());
    live.set_services(services_for::<Kiosk>(Some(host)).unwrap());
    idle(&mut live, 5);
    buy(&mut live);
    assert!(!shop(&live).ready());
    assert_eq!(store.asking(), None);
}
