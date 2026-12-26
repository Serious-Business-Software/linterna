//! What Google Play needs of the store's bridge (GS-16): the kind of each product, which the App Store knows by itself,
//! and an old purchase that comes again while the player buys the same consumable once more.

mod support;

use game::purchases::Outcome;
use std::sync::{Arc, Mutex};
use store::bridge::{BridgeStore, Link};
use store::{StoreBackend, StoreRequest};
use support::*;

#[derive(Clone, Default)]
struct Wire(Arc<Mutex<Vec<String>>>);

impl Link for Wire {
    fn name(&self) -> &'static str {
        "google-play"
    }

    fn send(&mut self, message: String) {
        self.0.lock().unwrap().push(message);
    }

    fn receive(&mut self) -> Option<String> {
        None
    }
}

#[test]
fn the_catalog_says_what_kind_each_product_is() {
    let wire = Wire::default();
    let mut store = BridgeStore::with_catalog(wire.clone());
    store.begin(StoreRequest::Products(&PRODUCTS));
    store.begin(StoreRequest::Refresh);
    let catalog = concat!(
        r#"{"catalog":[{"product":"full","kind":"unlock"},{"product":"gems","kind":"consumable"},"#,
        r#"{"product":"club","kind":"subscription","group":"club"},{"product":"old","kind":"unlock"}]}"#
    );
    assert_eq!(*wire.0.lock().unwrap(), [catalog, r#""refresh""#]);
}

#[test]
fn an_old_consumable_delivered_again_does_not_end_a_new_purchase_of_it() {
    let mut desk = open_desk(&[]);
    desk.bought("gems", "t1", 1);
    desk.results();
    desk.play(|store, ctx| store.buy(ctx, GEMS));
    desk.bought("gems", "t1", 1);
    assert_eq!(desk.game.waiting(), Some(GEMS), "the new one goes on");
    assert_eq!(desk.game.balance(GEMS), 1);
    assert!(desk.results().is_empty());
    desk.bought("gems", "t2", 1);
    assert_eq!(desk.game.balance(GEMS), 2);
    assert!(!desk.game.busy());
    assert_eq!(desk.results(), [(Some(GEMS), Outcome::Purchased)]);
}

#[test]
fn an_unlock_that_was_already_bought_still_ends_its_purchase() {
    let mut desk = open_desk(&[]);
    desk.bought("full", "t1", 1);
    desk.results();
    // The store lists nothing as owned, so the game may ask for it again.
    desk.store.sells_and_lists(&[]);
    desk.run();
    desk.play(|store, ctx| store.buy(ctx, FULL));
    desk.bought("full", "t1", 1);
    assert!(!desk.game.busy());
    assert_eq!(desk.results(), [(Some(FULL), Outcome::Purchased)]);
}
