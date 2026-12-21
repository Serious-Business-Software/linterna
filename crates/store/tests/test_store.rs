//! The pretend store takes no money and does everything a real one can do to a game: approve, cancel, leave pending,
//! refund, let a subscription end, go offline, and deliver again what was never finished.

mod support;

use game::purchases::{Outcome, Product, Purchases};
use game::save::{MemoryStore, SharedStore};
use game::{Inputs, TickCtx};
use services::Service;
use store::{NoStore, StoreService, TestStore};
use support::{CLUB, FULL, GEMS, MINUTE, NOW, PRODUCTS};

/// A game and its store service on a device whose saves are `slots`.
struct Play {
    service: StoreService,
    game: Purchases,
    outcomes: Vec<Outcome>,
    now: u64,
}

type Slots = SharedStore<MemoryStore>;

impl Play {
    fn on(store: &TestStore, slots: &Slots) -> Play {
        Play {
            service: StoreService::new("game", &PRODUCTS, store.clone(), slots.clone()),
            game: Purchases::default(),
            outcomes: Vec::new(),
            now: NOW,
        }
    }

    /// One tick: false when the service had nothing to say.
    fn tick(&mut self, act: impl FnOnce(&mut Purchases, &mut TickCtx)) -> bool {
        let signal = self.service.poll(self.now);
        self.game.update(&Inputs {
            signal,
            ..Inputs::default()
        });
        self.outcomes.extend(self.game.result().map(|r| r.outcome));
        let mut ctx = TickCtx::new(0, 0);
        act(&mut self.game, &mut ctx);
        for event in ctx.events() {
            self.service.handle(event, self.now);
        }
        signal.is_some() || !ctx.events().is_empty()
    }

    fn run(&mut self) {
        while self.tick(|_, _| {}) {}
    }

    fn buy(&mut self, product: u32) {
        self.run();
        self.tick(|game, ctx| game.buy(ctx, product));
        self.run();
    }
}

fn fresh() -> (TestStore, Slots) {
    (TestStore::new(), SharedStore::new(MemoryStore::default()))
}

#[test]
fn it_waits_for_someone_to_choose_how_the_purchase_ends() {
    let (store, slots) = fresh();
    let mut play = Play::on(&store, &slots);
    assert_eq!(store.asking(), None);
    play.buy(FULL);
    assert_eq!(store.asking(), Some(&PRODUCTS[0]));
    assert!(play.game.busy());
    store.answer(Outcome::Purchased);
    play.run();
    assert_eq!(store.asking(), None);
    assert!(play.game.owns(FULL));
    assert_eq!(play.outcomes, [Outcome::Purchased]);

    for outcome in [Outcome::Cancelled, Outcome::Failed] {
        play.buy(CLUB);
        store.answer(outcome);
        play.run();
        assert_eq!(play.outcomes.pop(), Some(outcome));
        assert!(!play.game.owns(CLUB));
    }
}

#[test]
fn it_can_answer_by_itself_and_shows_the_test_prices() {
    let (store, slots) = fresh();
    let store = store.answering(Outcome::Purchased);
    let mut play = Play::on(&store, &slots);
    play.buy(GEMS);
    play.buy(GEMS);
    assert_eq!(play.game.balance(GEMS), 2);
    let price = play.service.text("store.price", GEMS);
    assert_eq!(price.as_deref(), Some(PRODUCTS[GEMS as usize].test_price));
}

#[test]
fn a_pending_purchase_is_approved_later() {
    let (store, slots) = fresh();
    let mut play = Play::on(&store, &slots);
    play.buy(FULL);
    store.answer(Outcome::Pending);
    play.run();
    assert!(!play.game.owns(FULL) && !play.game.busy());
    drop(play);
    store.approve_pending();
    let mut play = Play::on(&store, &slots);
    play.run();
    assert!(play.game.owns(FULL));
    assert_eq!(play.outcomes, [Outcome::Purchased]);
}

#[test]
fn refunds_and_ended_subscriptions_are_taken_back() {
    let (store, slots) = fresh();
    let store = store.answering(Outcome::Purchased);
    let mut play = Play::on(&store, &slots);
    for product in [FULL, GEMS, CLUB] {
        play.buy(product);
    }
    assert!(play.game.owns(FULL) && play.game.owns(CLUB));
    store.refund("full");
    store.refund("gems");
    store.expire("club");
    play.run();
    assert!(!play.game.owns(FULL) && !play.game.owns(CLUB));
    assert_eq!(play.game.balance(GEMS), 0);
}

#[test]
fn a_new_phone_gets_everything_back_but_used_up_consumables() {
    let (store, slots) = fresh();
    let store = store.answering(Outcome::Purchased);
    let mut play = Play::on(&store, &slots);
    play.buy(FULL);
    play.buy(GEMS);
    let (_, new_phone) = fresh();
    let mut play = Play::on(&store, &new_phone);
    play.run();
    play.tick(|game, ctx| game.restore(ctx));
    play.run();
    assert!(play.game.owns(FULL));
    assert_eq!(play.game.balance(GEMS), 0);
    assert_eq!(play.outcomes, [Outcome::Restored]);
}

#[test]
fn offline_it_cannot_be_reached_and_then_it_can() {
    let (store, slots) = fresh();
    store.offline(true);
    let mut play = Play::on(&store, &slots);
    play.run();
    assert!(play.game.ready() && !play.game.open());
    store.offline(false);
    play.now += MINUTE;
    play.run();
    assert!(play.game.open());
}

#[test]
fn it_remembers_its_player_when_it_is_kept_in_the_saves() {
    let (_, slots) = fresh();
    let store = TestStore::kept_in(slots.clone(), "game").answering(Outcome::Purchased);
    Play::on(&store, &slots).buy(FULL);
    let (_, new_phone) = fresh();
    let mut play = Play::on(&TestStore::kept_in(slots, "game"), &new_phone);
    play.run();
    assert!(play.game.owns(FULL));
}

/// Rule 11: whatever the moment the app dies at, the player has exactly what they paid for.
#[test]
fn a_crash_at_any_tick_of_a_purchase_ends_with_one_delivery() {
    for product in [FULL, GEMS] {
        for ticks in 0..12 {
            let (store, slots) = fresh();
            let mut play = Play::on(&store, &slots);
            play.buy(product);
            store.answer(Outcome::Purchased);
            for _ in 0..ticks {
                play.tick(|_, _| {});
            }
            drop(play);
            let mut play = Play::on(&store, &slots);
            play.run();
            let sold: &Product = &PRODUCTS[product as usize];
            assert_eq!(
                play.game.owns(FULL),
                product == FULL,
                "{} after {ticks} ticks",
                sold.id
            );
            assert_eq!(
                play.game.balance(GEMS),
                u32::from(product == GEMS),
                "after {ticks} ticks"
            );
        }
    }
}

#[test]
fn a_build_without_a_store_says_so() {
    let mut service = StoreService::new("game", &PRODUCTS, NoStore, MemoryStore::default());
    let mut game = Purchases::default();
    while let Some(signal) = service.poll(NOW) {
        game.update(&Inputs {
            signal: Some(signal),
            ..Inputs::default()
        });
    }
    assert!(game.ready() && !game.open());
}
