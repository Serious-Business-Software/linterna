//! `Purchases` turns the store's signals into what a game asks about: is the shop open, is this owned, how many are
//! left, and what became of the last purchase. It asks for a purchase as an event and never guesses the answer.

use game::purchases::{self, Outcome, Purchases, StoreResult};
use game::{Event, Inputs, NetInputs, Signal, SignalKind, StateHasher, TickCtx};

fn say(kind: SignalKind, id: u32, value: i64) -> Inputs {
    Inputs {
        signal: Some(Signal { kind, id, value }),
        ..Inputs::default()
    }
}

/// A store that is open and has told of `gems` units of product 1.
fn shop(gems: i64) -> Purchases {
    let mut store = Purchases::default();
    store.update(&say(purchases::BALANCE, 1, gems));
    store.update(&say(purchases::STATUS, 0, 1));
    store
}

fn asks(run: impl FnOnce(&mut TickCtx)) -> Vec<Event> {
    let mut ctx = TickCtx::new(0, 0);
    run(&mut ctx);
    ctx.events().to_vec()
}

fn ask(kind: &'static str, id: u32, value: i32) -> Event {
    Event { kind, id, value }
}

fn hash(store: &Purchases) -> String {
    let mut h = StateHasher::new();
    store.hash_into(&mut h);
    h.finish().to_hex()
}

#[test]
fn a_new_store_knows_nothing_and_asks_for_nothing() {
    let mut store = Purchases::default();
    assert!(!store.ready() && !store.open() && !store.owns(0) && !store.busy());
    let events = asks(|ctx| {
        store.buy(ctx, 0);
        store.restore(ctx);
        store.manage(ctx);
        assert!(!store.spend(ctx, 1, 1));
    });
    assert!(events.is_empty());
    assert_eq!(store.waiting(), None);
}

#[test]
fn an_unavailable_store_is_ready_but_not_open_and_keeps_what_is_owned() {
    let mut store = shop(3);
    store.update(&say(purchases::OWNED, 0, 1));
    store.update(&say(purchases::STATUS, 0, 2));
    assert!(store.ready() && !store.open());
    assert!(store.owns(0));
    let spent = asks(|ctx| assert!(store.spend(ctx, 1, 1)));
    assert_eq!(spent, [ask(purchases::SPEND, 1, 1)]);
}

#[test]
fn ownership_is_one_bit_a_product() {
    let mut store = Purchases::default();
    store.update(&say(purchases::OWNED, 0, 1 << 31 | 1));
    store.update(&say(purchases::OWNED, 2, 0b10));
    let owned: Vec<u32> = (0..100).filter(|&p| store.owns(p)).collect();
    assert_eq!(owned, [0, 31, 65]);
    store.update(&say(purchases::OWNED, 0, 1));
    assert!(!store.owns(31), "a refund takes it back");
}

#[test]
fn buying_waits_until_the_store_answers() {
    let mut store = shop(0);
    let events = asks(|ctx| {
        store.buy(ctx, 4);
        store.buy(ctx, 5);
        store.restore(ctx);
    });
    assert_eq!(events, [ask(purchases::BUY, 4, 0)]);
    assert_eq!(store.waiting(), Some(4));

    store.update(&say(purchases::BUSY, 0, 5));
    assert_eq!(store.waiting(), Some(4));
    store.update(&say(purchases::BUSY, 0, 0));
    store.update(&say(purchases::RESULT, 5, Outcome::Cancelled.code()));
    assert_eq!(store.waiting(), None);
    assert_eq!(
        store.result(),
        Some(StoreResult {
            product: Some(4),
            outcome: Outcome::Cancelled
        })
    );
    store.update(&Inputs::default());
    assert_eq!(store.result(), None, "a result lasts one tick");
}

#[test]
fn restoring_is_busy_without_waiting_for_a_product() {
    let mut store = shop(0);
    let events = asks(|ctx| {
        store.restore(ctx);
        store.buy(ctx, 0);
    });
    assert_eq!(events, [ask(purchases::RESTORE, 0, 0)]);
    assert!(store.busy());
    assert_eq!(store.waiting(), None);
    store.update(&say(purchases::RESULT, 0, Outcome::NothingToRestore.code()));
    assert_eq!(store.result().unwrap().product, None);
}

#[test]
fn spending_never_goes_below_zero_and_counts_at_once() {
    let mut store = shop(5);
    let events = asks(|ctx| {
        assert!(store.spend(ctx, 1, 3));
        assert!(!store.spend(ctx, 1, 3));
        assert!(store.spend(ctx, 1, 2));
        assert!(!store.spend(ctx, 1, 1));
        assert!(!store.spend(ctx, 9, 1));
        assert!(store.spend(ctx, 1, 0), "nothing costs nothing");
    });
    assert_eq!(store.balance(1), 0);
    assert_eq!(
        events,
        [ask(purchases::SPEND, 1, 3), ask(purchases::SPEND, 1, 2)]
    );
}

#[test]
fn an_online_match_has_no_shop() {
    let mut store = shop(5);
    store.update(&Inputs {
        net: Some(NetInputs::default()),
        ..Inputs::default()
    });
    assert!(!store.open());
    let events = asks(|ctx| {
        store.buy(ctx, 0);
        assert!(!store.spend(ctx, 1, 1));
    });
    assert!(events.is_empty());
    store.update(&Inputs::default());
    assert!(store.open());
}

#[test]
fn a_store_that_starts_over_is_not_ready_whatever_the_save_said() {
    let mut store = shop(0);
    store.update(&say(purchases::OWNED, 0, 1));
    let saved = serde_json::to_string(&store).unwrap();
    let mut loaded: Purchases = serde_json::from_str(&saved).unwrap();
    assert_eq!(loaded, store);
    loaded.update(&say(purchases::STATUS, 0, 0));
    assert!(!loaded.ready());
    assert!(loaded.owns(0), "until the store says otherwise");
}

#[test]
fn everything_a_game_can_read_is_in_the_hash() {
    let base = shop(5);
    for signal in [
        say(purchases::STATUS, 0, 2),
        say(purchases::OWNED, 0, 1),
        say(purchases::BALANCE, 1, 4),
        say(purchases::BUSY, 0, 1),
        say(purchases::RESULT, 1, 1),
    ] {
        let mut store = base.clone();
        store.update(&signal);
        assert_ne!(hash(&store), hash(&base), "{signal:?}");
    }
    let mut told = base.clone();
    told.update(&say(purchases::OWNED, 7, 0));
    assert_eq!(hash(&told), hash(&base), "owning nothing is owning nothing");
}

#[test]
fn values_from_a_broken_or_newer_host_do_no_harm() {
    let mut store = shop(5);
    store.update(&say(purchases::RESULT, 1, 99));
    assert_eq!(store.result(), None);
    store.update(&say(purchases::BALANCE, 1, -7));
    assert_eq!(store.balance(1), 0);
    store.update(&say(purchases::BALANCE, 1, i64::MAX));
    assert_eq!(store.balance(1), u32::MAX);
    store.update(&say(purchases::STATUS, 0, 77));
    assert!(store.ready() && !store.open());
    store.update(&say(purchases::BUSY, 0, i64::MIN));
    assert_eq!(store.waiting(), None);
}

#[test]
fn outcome_codes_are_fixed() {
    // Part of the replay format: these numbers must never change.
    let codes = [
        (Outcome::Purchased, 1),
        (Outcome::Restored, 2),
        (Outcome::NothingToRestore, 3),
        (Outcome::Cancelled, 4),
        (Outcome::Pending, 5),
        (Outcome::Failed, 6),
        (Outcome::Unavailable, 7),
    ];
    for (outcome, code) in codes {
        assert_eq!(outcome.code(), code);
        assert_eq!(Outcome::from_code(code), Some(outcome));
    }
    assert_eq!(Outcome::from_code(0), None);
    assert_eq!(Outcome::from_code(8), None);
}
