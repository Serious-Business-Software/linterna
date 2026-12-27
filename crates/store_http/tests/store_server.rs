//! What a store server knows reaches the game: prices, what is owned, and purchases until they are finished.

mod support;

use game::purchases::Outcome;
use game::save::MemoryStore;
use serde_json::json;
use services::Service;
use std::net::TcpListener;
use std::time::{Duration, Instant};
use store::{Listing, StoreAnswer, StoreBackend, StoreRequest, StoreService, TransactionId};
use store_http::{HttpStore, HttpStoreConfig};
use support::*;

#[test]
fn products_come_with_the_servers_price_and_none_without_one() {
    let server = Server::start();
    let mut store = HttpStore::new(server.config()).unwrap();
    store.begin(StoreRequest::Products(&PRODUCTS));
    let listing = Listing {
        product: "full".into(),
        title: "Full game".into(),
        price: "4,99 €".into(),
    };
    assert_eq!(next(&mut store), StoreAnswer::Products(vec![listing]));
}

#[test]
fn a_paid_purchase_comes_again_until_it_is_finished() {
    let server = Server::start();
    let transaction = TransactionId(server.pay("full", None));
    let bought = StoreAnswer::Bought {
        product: "full".into(),
        transaction: transaction.clone(),
        quantity: 2,
    };
    for _ in 0..2 {
        let mut store = HttpStore::new(server.config()).unwrap();
        store.begin(StoreRequest::Refresh);
        assert_eq!(next(&mut store), StoreAnswer::Owned(vec!["full".into()]));
        assert_eq!(next(&mut store), bought);
    }
    let mut store = HttpStore::new(server.config()).unwrap();
    for _ in 0..2 {
        store.begin(StoreRequest::Finish(transaction.clone()));
        assert_eq!(next(&mut store), StoreAnswer::Finished(transaction.clone()));
    }
    assert_eq!(
        server.asked("/finish")[0],
        json!({ "transaction": transaction })
    );
    store.begin(StoreRequest::Restore);
    assert_eq!(next(&mut store), StoreAnswer::Owned(vec!["full".into()]));
    let restored = StoreAnswer::Ended {
        product: None,
        outcome: Outcome::Restored,
    };
    assert_eq!(next(&mut store), restored);
}

#[test]
fn a_server_that_fails_makes_the_store_unavailable_and_says_why() {
    let server = Server::start();
    let mut store = HttpStore::new(server.config()).unwrap();
    for (status, body) in [(500, ""), (302, ""), (200, "not json"), (200, "{}")] {
        server.instead("/entitlements", status, body);
        for request in [StoreRequest::Refresh, StoreRequest::Restore] {
            store.begin(request);
            let why = unavailable(&mut store);
            assert!(why.starts_with("entitlements: "), "{why}");
        }
    }
    assert!(
        server.asked("/elsewhere").is_empty(),
        "a redirect must not be followed"
    );
    server.instead("/entitlements", 200, &" ".repeat(2 << 20));
    store.begin(StoreRequest::Refresh);
    unavailable(&mut store);
    server.instead("/finish", 503, "");
    store.begin(StoreRequest::Finish(TransactionId("tx".into())));
    assert!(unavailable(&mut store).contains("503"));
}

#[test]
fn the_token_is_in_no_name_and_no_error() {
    let server = Server::start();
    let token = "another-secret";
    let config = HttpStoreConfig {
        token: Some(token.into()),
        ..server.config()
    };
    let mut store = HttpStore::new(config).unwrap();
    store.begin(StoreRequest::Refresh);
    let why = unavailable(&mut store);
    assert!(why.contains("401") && !why.contains(token), "{why}");
    assert_eq!(store.id(), format!("http:{}", server.url));
    assert!(!format!("{store:?}").contains(token));
}

#[test]
fn neither_asking_nor_leaving_waits_for_a_server_that_hangs() {
    let silent = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", silent.local_addr().unwrap());
    let mut store = HttpStore::new(HttpStoreConfig::new(url, "garden")).unwrap();
    let since = Instant::now();
    store.begin(StoreRequest::Refresh);
    store.begin(StoreRequest::Restore);
    let _reached = silent.accept().unwrap();
    assert_eq!(store.poll(), None);
    drop(store);
    assert!(since.elapsed() < Duration::from_secs(5));
}

#[test]
fn the_store_service_runs_on_it() {
    let server = Server::start();
    server.pay("full", None);
    let store = HttpStore::new(server.config()).unwrap();
    let mut service = StoreService::new("garden", &PRODUCTS, store, MemoryStore::default());
    let since = Instant::now();
    let mut heard = Vec::new();
    while server.asked("/finish").is_empty() {
        assert!(since.elapsed() < Duration::from_secs(5), "{heard:?}");
        heard.extend(service.poll(100).map(|s| (s.kind, s.value)));
    }
    assert_eq!(
        service.problems(),
        ["the store does not list \"gems\", so it cannot be bought"]
    );
}
