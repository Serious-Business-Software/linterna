//! `StoreService` runs one purchase at a time, and records a purchase before it finishes it with the store and before
//! the game hears of it, so a crash at any point ends with one delivery.

mod support;

use game::Event;
use game::purchases::{self, Outcome};
use services::Service;
use store::{Ledger, StoreAnswer, TransactionId};
use support::*;

#[test]
fn a_purchase_is_recorded_then_finished_then_told() {
    let mut desk = open_desk(&[]);
    desk.play(|store, ctx| store.buy(ctx, FULL));
    assert_eq!(desk.store.asked(), ["buy full"]);
    assert_eq!(desk.game.waiting(), Some(FULL));
    desk.bought("full", "t1", 1);
    assert_eq!(desk.store.asked(), ["finish t1"]);
    assert!(desk.ledger().owns(&PRODUCTS[0], NOW));
    assert!(desk.game.owns(FULL) && !desk.game.busy());
    assert_eq!(desk.results(), [(Some(FULL), Outcome::Purchased)]);
}

#[test]
fn state_reaches_the_game_before_the_result() {
    let mut desk = open_desk(&[]);
    desk.play(|store, ctx| store.buy(ctx, GEMS));
    desk.store.say(StoreAnswer::Bought {
        product: "gems".into(),
        transaction: TransactionId("t1".into()),
        quantity: 3,
    });
    let kinds: Vec<_> = desk.run().iter().map(|s| s.kind).collect();
    assert_eq!(
        kinds,
        [purchases::BALANCE, purchases::BUSY, purchases::RESULT]
    );
    assert_eq!(desk.game.balance(GEMS), 3);
}

#[test]
fn finishing_is_tried_again_until_the_store_confirms_it() {
    let mut desk = open_desk(&[]);
    desk.bought("gems", "t1", 1);
    assert_eq!(desk.store.asked(), ["finish t1"]);
    let mut tries = 0;
    for _ in 0..30 {
        desk.wait(MINUTE);
        tries += desk
            .store
            .asked()
            .iter()
            .filter(|a| *a == "finish t1")
            .count();
    }
    assert!((4..15).contains(&tries), "{tries} tries in half an hour");
    desk.store
        .say(StoreAnswer::Finished(TransactionId("t1".into())));
    for _ in 0..30 {
        desk.wait(MINUTE);
    }
    assert!(desk.store.asked().is_empty());
}

#[test]
fn a_crash_before_the_store_heard_finish_delivers_once() {
    let mut desk = open_desk(&[]);
    desk.bought("gems", "t1", 1);
    let mut desk = desk.restart();
    desk.run();
    assert_eq!(desk.store.asked(), ["products 4", "refresh", "finish t1"]);
    desk.store.sells_and_lists(&[]);
    desk.bought("gems", "t1", 1);
    desk.bought("gems", "t1", 1);
    assert_eq!(desk.game.balance(GEMS), 1);
    assert!(desk.results().is_empty(), "it is old news");
}

#[test]
fn a_purchase_that_cannot_be_recorded_is_given_but_not_finished() {
    let mut desk = open_desk(&[]);
    *desk.slots.full.lock().unwrap() = true;
    desk.bought("full", "t1", 1);
    assert!(desk.game.owns(FULL));
    assert!(
        desk.store.asked().is_empty(),
        "or a crash now would lose it"
    );
    assert!(desk.service.problems()[0].contains("disk is full"));
    *desk.slots.full.lock().unwrap() = false;
    desk.wait(MINUTE);
    assert_eq!(desk.store.asked(), ["finish t1"]);
    assert!(desk.ledger().owns(&PRODUCTS[0], NOW));
}

#[test]
fn every_ending_frees_the_shop() {
    for outcome in [
        Outcome::Cancelled,
        Outcome::Pending,
        Outcome::Failed,
        Outcome::Unavailable,
    ] {
        let mut desk = open_desk(&[]);
        desk.play(|store, ctx| store.buy(ctx, FULL));
        desk.ended(Some("full"), outcome);
        assert!(!desk.game.busy() && !desk.game.owns(FULL));
        assert_eq!(desk.results(), [(Some(FULL), outcome)]);
    }
}

#[test]
fn a_pending_purchase_arrives_later_even_after_a_restart() {
    let mut desk = open_desk(&[]);
    desk.play(|store, ctx| store.buy(ctx, FULL));
    desk.ended(Some("full"), Outcome::Pending);
    let mut desk = desk.restart();
    desk.store.sells_and_lists(&[]);
    desk.bought("full", "t1", 1);
    assert!(desk.game.owns(FULL));
    assert_eq!(desk.results(), [(Some(FULL), Outcome::Purchased)]);
}

#[test]
fn a_store_that_never_answers_does_not_hold_the_shop() {
    let mut desk = open_desk(&[]);
    desk.play(|store, ctx| store.buy(ctx, FULL));
    desk.wait(9 * MINUTE);
    assert!(desk.game.busy(), "a player may take a while");
    desk.wait(2 * MINUTE);
    assert_eq!(desk.results(), [(Some(FULL), Outcome::Failed)]);
    desk.bought("full", "t1", 1);
    assert!(desk.game.owns(FULL), "paid is paid");
}

#[test]
fn only_one_thing_at_a_time_and_every_request_is_answered() {
    let mut desk = open_desk(&["full"]);
    desk.play(|store, ctx| store.buy(ctx, GEMS));
    desk.store.asked();
    // Requests a careless game could emit by itself.
    let ask = |kind, id| Event { kind, id, value: 0 };
    for event in [ask(purchases::BUY, CLUB), ask(purchases::RESTORE, 0)] {
        desk.service.handle(&event, desk.now);
    }
    desk.run();
    assert!(desk.store.asked().is_empty());
    assert_eq!(desk.game.waiting(), Some(GEMS));
    assert_eq!(
        desk.results(),
        [(Some(CLUB), Outcome::Failed), (None, Outcome::Failed)]
    );
    desk.ended(Some("gems"), Outcome::Cancelled);
    desk.results();

    desk.play(|store, ctx| store.buy(ctx, OLD));
    desk.play(|store, ctx| store.buy(ctx, 77));
    desk.play(|store, ctx| store.buy(ctx, FULL));
    assert!(desk.store.asked().is_empty());
    assert!(!desk.game.busy());
    assert_eq!(
        desk.results(),
        [
            (Some(OLD), Outcome::Failed),
            (Some(77), Outcome::Failed),
            (Some(FULL), Outcome::Purchased),
        ]
    );
}

#[test]
fn restoring_says_whether_anything_came_back() {
    let mut desk = open_desk(&[]);
    desk.play(|store, ctx| store.restore(ctx));
    assert_eq!(desk.store.asked(), ["restore"]);
    desk.ended(None, Outcome::Restored);
    assert_eq!(desk.results(), [(None, Outcome::NothingToRestore)]);

    desk.play(|store, ctx| store.restore(ctx));
    desk.store.say(StoreAnswer::Owned(vec!["club".into()]));
    desk.ended(None, Outcome::Restored);
    assert!(desk.game.owns(CLUB));
    assert_eq!(desk.results(), [(None, Outcome::Restored)]);
    desk.play(|store, ctx| store.manage(ctx));
    assert_eq!(desk.store.asked(), ["restore", "manage"]);
}

#[test]
fn a_refund_and_an_ended_subscription_are_taken_back() {
    let mut desk = open_desk(&["club"]);
    desk.bought("gems", "t1", 5);
    desk.store
        .say(StoreAnswer::Refunded(TransactionId("t1".into())));
    desk.service.resumed(desk.now);
    assert_eq!(desk.store.asked(), ["finish t1", "refresh"]);
    desk.store.say(StoreAnswer::Owned(vec![]));
    desk.run();
    assert_eq!(desk.game.balance(GEMS), 0);
    assert!(!desk.game.owns(CLUB));
}

#[test]
fn a_store_that_goes_away_ends_a_purchase_under_way() {
    let mut desk = open_desk(&[]);
    desk.play(|store, ctx| store.buy(ctx, FULL));
    desk.store
        .say(StoreAnswer::Unavailable("no network".into()));
    desk.run();
    assert!(!desk.game.open() && !desk.game.busy());
    assert_eq!(desk.results(), [(Some(FULL), Outcome::Unavailable)]);
    assert!(desk.service.problems()[0].contains("no network"));
    desk.store.say(StoreAnswer::Owned(vec!["full".into()]));
    desk.run();
    assert!(desk.game.owns(FULL));
    assert!(!desk.game.open(), "until it lists its products again too");
}

#[test]
fn a_purchase_this_version_does_not_sell_is_left_for_one_that_does() {
    let mut desk = open_desk(&[]);
    desk.bought("season_9", "t1", 1);
    desk.bought("season_9", "t1", 1);
    assert!(desk.store.asked().is_empty() && desk.results().is_empty());
    assert_eq!(desk.service.problems().len(), 1);
}

#[test]
fn spending_is_recorded_and_the_ledger_has_the_last_word_on_the_balance() {
    let desk = new_desk();
    let mut ledger = Ledger::default();
    ledger.bought("gems", &TransactionId("t1".into()), 5, NOW);
    ledger.finished(&TransactionId("t1".into()));
    ledger.save(&mut desk.slots.clone(), "game").unwrap();
    let mut desk = desk.restart();
    desk.store.sells_and_lists(&[]);
    desk.run();
    desk.play(|store, ctx| {
        assert!(store.spend(ctx, GEMS, 2));
        assert!(store.spend(ctx, GEMS, 1));
    });
    assert_eq!(desk.game.balance(GEMS), 2);
    // A game that remembers more than there is.
    let spend = Event {
        kind: purchases::SPEND,
        id: GEMS,
        value: 100,
    };
    desk.service.handle(&spend, desk.now);
    desk.run();
    assert_eq!(desk.game.balance(GEMS), 0);
    let mut desk = desk.restart();
    desk.run();
    assert_eq!(desk.game.balance(GEMS), 0);
}

#[test]
fn a_store_out_of_reach_is_tried_again() {
    let desk = open_desk(&["full"]);
    let mut desk = desk.restart();
    desk.run();
    assert!(desk.game.owns(FULL) && !desk.game.ready());
    desk.wait(11_000);
    assert!(desk.game.ready() && !desk.game.open() && desk.game.owns(FULL));
    desk.store.asked();
    desk.wait(MINUTE);
    assert_eq!(desk.store.asked(), ["products 4", "refresh"]);
    desk.store.sells_and_lists(&["full"]);
    desk.run();
    assert!(desk.game.open());
}
