//! A game open twice (two tabs or two windows) shares one ledger, and a ledger that can't be read is never replaced.

mod support;

use game::purchases::Outcome;
use game::save::{MemoryStore, SaveStore, SharedStore};
use services::Service;
use std::sync::{Arc, Mutex};
use store::{Ledger, Listing, StoreAnswer, StoreBackend, StoreRequest, StoreService, TestStore};
use support::*;

/// The same game started once more on the same device, with its shop open.
fn second(first: &Desk) -> Desk {
    let mut other = desk(Puppet::default(), first.slots.clone(), first.now);
    other.store.sells_and_lists(&[]);
    other.run();
    other
}

#[test]
fn a_purchase_in_one_window_is_not_lost_to_the_other() {
    let mut a = open_desk(&[]);
    let mut b = second(&a);
    a.bought("gems", "T1", 5);
    b.service.resumed(b.now);
    b.store.say(StoreAnswer::Owned(vec![]));
    b.run();
    assert_eq!(a.ledger().balance("gems"), 5);
    assert_eq!(b.game.balance(GEMS), 5, "and the other window hears of it");
}

#[test]
fn two_windows_cannot_spend_the_same_units() {
    let mut a = open_desk(&[]);
    a.bought("gems", "T1", 5);
    let mut b = second(&a);
    a.play(|game, ctx| assert!(game.spend(ctx, GEMS, 5)));
    b.play(|game, ctx| assert!(game.spend(ctx, GEMS, 3)));
    assert_eq!(b.game.balance(GEMS), 0, "the host has none left");
    assert_eq!(a.ledger().balance("gems"), 0);
}

/// Slots whose ledger can't be read for now.
#[derive(Clone)]
struct Locked(Slots, Arc<Mutex<bool>>);

impl SaveStore for Locked {
    fn read(&self, slot: &str) -> Result<Option<String>, String> {
        match *self.1.lock().unwrap() {
            true => Err("in use".into()),
            false => self.0.read(slot),
        }
    }
    fn write(&mut self, slot: &str, text: &str) -> Result<(), String> {
        self.0.write(slot, text)
    }
    fn remove(&mut self, slot: &str) -> Result<bool, String> {
        self.0.remove(slot)
    }
    fn slots(&self) -> Result<Vec<String>, String> {
        self.0.slots()
    }
}

#[test]
fn a_ledger_that_cannot_be_read_is_left_alone_until_it_can() {
    let mut first = open_desk(&[]);
    first.bought("gems", "T1", 5);
    let (slots, now) = (first.slots.clone(), first.now);
    let locked = Locked(slots.clone(), Arc::new(Mutex::new(true)));
    let store = Puppet::default();
    let mut desk = desk(store.clone(), slots, now);
    desk.service = StoreService::new("game", &PRODUCTS, store.clone(), locked.clone());
    desk.store.sells_and_lists(&[]);
    desk.run();
    desk.bought("gems", "T2", 1);
    assert!(desk.service.problems().iter().any(|p| p.contains("in use")));
    assert_eq!(desk.ledger().balance("gems"), 5, "not replaced");
    assert!(!store.asked().contains(&"finish T2".into()), "not recorded");

    *locked.1.lock().unwrap() = false;
    desk.wait(2_000);
    assert_eq!(desk.ledger().balance("gems"), 6);
    assert_eq!(desk.game.balance(GEMS), 6);
    assert!(store.asked().contains(&"finish T2".into()));
}

#[test]
fn coming_back_online_opens_the_shop_at_once() {
    let mut desk = new_desk();
    desk.store.say(StoreAnswer::Unavailable("offline".into()));
    desk.run();
    desk.store.asked();
    desk.service.resumed(desk.now);
    assert_eq!(desk.store.asked(), ["products 4", "refresh"]);
}

#[test]
fn what_the_store_does_not_list_cannot_be_bought() {
    let mut desk = new_desk();
    let full = Listing {
        product: "full".into(),
        title: "Full".into(),
        price: "$1".into(),
    };
    desk.store.say(StoreAnswer::Products(vec![full]));
    desk.store.say(StoreAnswer::Owned(vec![]));
    desk.run();
    desk.store.asked();
    let problems = desk.service.problems();
    assert_eq!(problems.len(), 2, "gems and club, once each: {problems:?}");
    desk.play(|game, ctx| game.buy(ctx, CLUB));
    assert_eq!(desk.results(), [(Some(CLUB), Outcome::Failed)]);
    assert!(desk.store.asked().is_empty());
}

fn transactions(store: &mut TestStore) -> Vec<StoreAnswer> {
    let all = std::iter::from_fn(|| store.poll());
    all.filter(|a| matches!(a, StoreAnswer::Bought { .. } | StoreAnswer::Owned(_)))
        .collect()
}

#[test]
fn the_pretend_store_never_uses_a_transaction_twice() {
    let slots = SharedStore::new(MemoryStore::default());
    let mut store = TestStore::kept_in(slots.clone(), "game").answering(Outcome::Purchased);
    let buy = |store: &mut TestStore| {
        store.begin(StoreRequest::Products(&PRODUCTS));
        store.begin(StoreRequest::Buy {
            product: "gems".into(),
        });
        match transactions(store).pop() {
            Some(StoreAnswer::Bought { transaction, .. }) => transaction,
            other => panic!("{other:?}"),
        }
    };
    let first = buy(&mut store);
    store.refund("gems");
    let mut store = TestStore::kept_in(slots, "game").answering(Outcome::Purchased);
    assert_ne!(buy(&mut store), first);
}

#[test]
fn the_pretend_store_in_two_windows_has_one_player() {
    let slots = SharedStore::new(MemoryStore::default());
    let open = || TestStore::kept_in(slots.clone(), "game").answering(Outcome::Purchased);
    let (mut a, mut b) = (open(), open());
    for store in [&mut a, &mut b] {
        store.begin(StoreRequest::Products(&PRODUCTS));
    }
    a.begin(StoreRequest::Buy {
        product: "full".into(),
    });
    b.begin(StoreRequest::Refresh);
    let owned = StoreAnswer::Owned(vec!["full".into()]);
    assert!(transactions(&mut b).contains(&owned));
}

#[test]
fn a_ledger_keeps_the_most_that_either_side_knows() {
    let id = |n: &str| store::TransactionId(n.into());
    let mut a = Ledger::default();
    a.bought("gems", &id("T1"), 5, 1);
    let mut b = a.clone();
    a.finished(&id("T1"));
    a.spend("gems", 2);
    b.bought("gems", &id("T2"), 1, 2);
    b.refunded(&id("T3"));
    a.merge(b);
    assert_eq!(a.balance("gems"), 4);
    let open: Vec<_> = a.unfinished().cloned().collect();
    assert_eq!(open, [id("T2")]);
    assert!(!a.bought("gems", &id("T3"), 1, 3));
}
