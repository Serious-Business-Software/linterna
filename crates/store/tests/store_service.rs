//! `StoreService` tells a game what is sold and owned: from the store while it can be reached, and from the ledger
//! while it cannot.

mod support;

use game::purchases;
use game::save::SaveStore;
use services::Service;
use store::{Ledger, StoreAnswer};
use support::*;

#[test]
fn it_starts_by_asking_and_opens_when_the_store_has_answered() {
    let mut desk = new_desk();
    let said = desk.run();
    assert_eq!((said[0].kind, said[0].value), (purchases::STATUS, 0));
    assert_eq!(desk.store.asked(), ["products 4", "refresh"]);
    assert!(!desk.game.ready());
    desk.store.sells_and_lists(&["full"]);
    let said = desk.run();
    assert_eq!(said.last().unwrap().kind, purchases::STATUS);
    assert!(desk.game.open() && desk.game.owns(FULL) && !desk.game.owns(CLUB));
    assert_eq!(
        desk.service.text("store.price", FULL).as_deref(),
        Some("4,99 €")
    );
    assert_eq!(
        desk.service.text("store.title", GEMS).as_deref(),
        Some("GEMS")
    );
    assert_eq!(desk.service.text("store.price", OLD), None);
}

#[test]
fn offline_the_ledgers_last_answer_stands() {
    let mut desk = open_desk(&["full"]).restart();
    desk.run();
    assert!(desk.game.owns(FULL) && !desk.game.ready());
    desk.wait(11_000);
    assert!(desk.game.ready() && !desk.game.open() && desk.game.owns(FULL));
    desk.store.sells_and_lists(&["full"]);
    desk.run();
    assert!(desk.game.open(), "a late answer still counts");
}

#[test]
fn coming_back_to_the_app_asks_again_what_is_owned() {
    let mut desk = open_desk(&["club"]);
    desk.service.resumed(desk.now);
    assert_eq!(desk.store.asked(), ["refresh"]);
    desk.store.say(StoreAnswer::Owned(vec![]));
    desk.run();
    assert!(!desk.game.owns(CLUB));
}

#[test]
fn a_damaged_ledger_is_reported() {
    let desk = new_desk();
    let mut slots = desk.slots.clone();
    slots.write(&Ledger::slot("game"), "{}").unwrap();
    let mut desk = desk.restart();
    assert!(desk.service.problems()[0].contains("set aside"));
    assert!(desk.service.problems().is_empty());
}
