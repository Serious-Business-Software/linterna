//! A purchase is paid on a page in the player's browser, and only the server says that it was paid.

mod support;

use game::purchases::{Outcome, Product};
use serde_json::json;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;
use store::{StoreAnswer, StoreBackend, StoreRequest, conformance};
use store_http::{HttpStore, HttpStoreConfig};
use support::*;

const SOON: Duration = Duration::from_millis(5);

fn quick(server: &Server) -> HttpStoreConfig {
    HttpStoreConfig {
        check_every: SOON,
        ..server.config()
    }
}

/// A store whose pages open here instead of in a browser.
fn open(config: HttpStoreConfig) -> (HttpStore, Receiver<String>) {
    let (page, pages) = channel();
    let opener = move |url: &str| page.send(url.to_owned()).map_err(|e| e.to_string());
    (HttpStore::opening_with(config, opener).unwrap(), pages)
}

fn buy(store: &mut HttpStore, pages: &Receiver<String>) -> String {
    let product = "full".into();
    store.begin(StoreRequest::Buy { product });
    pages.recv_timeout(Duration::from_secs(5)).unwrap()
}

fn ended(outcome: Outcome) -> StoreAnswer {
    let product = Some("full".into());
    StoreAnswer::Ended { product, outcome }
}

/// Waits until the server was asked for the entitlements `more` times again, and has answered all but the last.
fn looked(server: &Server, more: usize) {
    let since = std::time::Instant::now();
    let before = server.asked("/entitlements").len();
    while server.asked("/entitlements").len() < before + more {
        assert!(since.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn a_purchase_opens_the_servers_page_and_ends_when_the_server_says_it_is_paid() {
    let server = Server::start();
    let (mut store, pages) = open(quick(&server));
    assert_eq!(buy(&mut store, &pages), "https://pay.example/co-1");
    assert_eq!(server.asked("/checkout"), [json!({ "product": "full" })]);
    // A page that is open is not a payment, nor is one for another checkout.
    looked(&server, 3);
    assert_eq!(store.poll(), None);
    server.pay("gems", Some("co-0"));
    looked(&server, 3);
    assert_eq!(store.poll(), None);
    assert!(store.sheet().is_some());
    server.pay("full", Some("co-1"));
    assert_eq!(next(&mut store), StoreAnswer::Owned(vec!["full".into()]));
    let mut bought = Vec::new();
    for _ in 0..2 {
        if let StoreAnswer::Bought { product, .. } = next(&mut store) {
            bought.push(product);
        }
    }
    assert_eq!(bought, ["gems", "full"]);
    assert_eq!(store.sheet(), None);
}

#[test]
fn a_checkout_that_ends_without_a_payment_says_how() {
    let server = Server::start();
    let (mut store, pages) = open(quick(&server));
    let ends = [
        ("cancelled", Outcome::Cancelled),
        ("failed", Outcome::Failed),
        ("pending", Outcome::Pending),
    ];
    for (number, (state, outcome)) in (1..).zip(ends) {
        buy(&mut store, &pages);
        let checkout = format!("co-{number}");
        let end = json!({ "checkout": checkout, "state": state });
        server.state().checkouts.push(end);
        assert!(matches!(next(&mut store), StoreAnswer::Owned(_)));
        assert_eq!(next(&mut store), ended(outcome));
        assert_eq!(store.sheet(), None);
    }
}

#[test]
fn the_player_can_open_the_page_again_or_stop_waiting_and_a_late_payment_still_counts() {
    let server = Server::start();
    let (mut store, pages) = open(quick(&server));
    let page = buy(&mut store, &pages);
    let sheet = store.sheet().unwrap();
    assert_eq!(sheet.choices, ["Open the page again", "Cancel"]);
    store.choose(0);
    assert_eq!(pages.recv_timeout(Duration::from_secs(5)).unwrap(), page);
    store.choose(1);
    assert_eq!(store.sheet(), None);
    assert_eq!(next(&mut store), ended(Outcome::Cancelled));
    server.pay("full", Some("co-1"));
    store.begin(StoreRequest::Refresh);
    assert!(matches!(next(&mut store), StoreAnswer::Owned(_)));
    assert!(matches!(next(&mut store), StoreAnswer::Bought { .. }));
}

#[test]
fn nobody_waits_for_a_checkout_forever() {
    let server = Server::start();
    let (mut store, pages) = open(HttpStoreConfig {
        wait: Duration::from_millis(30),
        ..quick(&server)
    });
    buy(&mut store, &pages);
    assert_eq!(next(&mut store), ended(Outcome::Failed));
    assert_eq!(store.sheet(), None);
}

#[test]
fn a_server_that_is_away_for_a_moment_does_not_end_a_checkout() {
    let server = Server::start();
    let (mut store, pages) = open(quick(&server));
    buy(&mut store, &pages);
    server.instead("/entitlements", 503, "");
    looked(&server, 3);
    store.begin(StoreRequest::Refresh);
    looked(&server, 3);
    assert_eq!(store.poll(), None);
    server.state().instead.clear();
    server.pay("full", Some("co-1"));
    assert!(matches!(next(&mut store), StoreAnswer::Owned(_)));
    assert!(matches!(next(&mut store), StoreAnswer::Bought { .. }));
}

#[test]
fn only_a_safe_address_is_opened() {
    let server = Server::start();
    let (mut store, pages) = open(quick(&server));
    for url in [
        "http://pay.example/co-1",
        "http://localhost.example.com/",
        "http://127.0.0.1@evil.example/",
        "https://bank.example@evil.example/",
        "file:///Applications/Calculator.app",
        "javascript:alert(1)",
        "-a Calculator",
        "https://pay.example/\" & calc",
        "",
    ] {
        let page = json!({ "checkout": "co-1", "url": url }).to_string();
        server.instead("/checkout", 200, &page);
        server.instead("/manage", 200, &page);
        let product = "full".into();
        for request in [StoreRequest::Buy { product }, StoreRequest::Manage] {
            store.begin(request);
            let why = unavailable(&mut store);
            assert!(why.contains("address"), "{url}: {why}");
        }
        assert_eq!(store.sheet(), None);
    }
    assert!(pages.try_recv().is_err());
    let page = json!({ "checkout": "co-1", "url": "http://127.0.0.1:9/pay?id=1&x=%20#top" });
    server.instead("/checkout", 200, &page.to_string());
    assert!(buy(&mut store, &pages).ends_with("#top"));
}

#[test]
fn a_refused_product_fails_and_a_broken_server_is_unavailable() {
    let server = Server::start();
    let (mut store, pages) = open(quick(&server));
    let product = || "full".into();
    for status in [400, 404, 409, 422] {
        server.instead("/checkout", status, r#"{"error": "not_sold"}"#);
        store.begin(StoreRequest::Buy { product: product() });
        assert_eq!(next(&mut store), ended(Outcome::Failed));
    }
    let paid = r#"{"outcome": "purchased", "transaction": "tx-1"}"#;
    let nameless = r#"{"url": "https://pay.example/co-1"}"#;
    for (status, body) in [
        (401, ""),
        (429, ""),
        (500, ""),
        (200, paid),
        (200, nameless),
    ] {
        server.instead("/checkout", status, body);
        store.begin(StoreRequest::Buy { product: product() });
        unavailable(&mut store);
    }
    assert!(pages.try_recv().is_err());
}

#[test]
fn a_browser_that_does_not_open_makes_the_store_unavailable() {
    let server = Server::start();
    let opener = |_: &str| Err("no browser".to_owned());
    let mut store = HttpStore::opening_with(quick(&server), opener).unwrap();
    let product = "full".into();
    store.begin(StoreRequest::Buy { product });
    assert!(unavailable(&mut store).contains("no browser"));
    assert_eq!(store.sheet(), None);
}

#[test]
fn managing_a_subscription_opens_the_customer_page_if_there_is_one() {
    let server = Server::start();
    let (mut store, pages) = open(quick(&server));
    store.begin(StoreRequest::Manage);
    let page = pages.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(page, "https://pay.example/customer");
    server.instead("/manage", 404, "");
    store.begin(StoreRequest::Manage);
    store.begin(StoreRequest::Refresh);
    assert!(matches!(next(&mut store), StoreAnswer::Owned(_)));
    assert!(pages.try_recv().is_err());
}

#[test]
fn it_keeps_every_rule_of_a_store() {
    static SOLD: [Product; 1] = [Product::unlock("full", "Full game", "")];
    let server = Server::start();
    let (page, pages) = channel::<String>();
    let opener = move |url: &str| page.send(url.to_owned()).map_err(|e| e.to_string());
    conformance::check(
        &SOLD,
        Duration::from_millis(1_000),
        || HttpStore::opening_with(quick(&server), opener.clone()).unwrap(),
        |outcome| {
            let page = pages.recv_timeout(Duration::from_secs(5)).unwrap();
            let checkout = page.rsplit('/').next().unwrap();
            if outcome == Outcome::Purchased {
                server.pay("full", Some(checkout));
            } else {
                let end = json!({ "checkout": checkout, "state": "cancelled" });
                server.state().checkouts.push(end);
            }
        },
    )
    .unwrap();
}
