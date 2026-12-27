//! The player is told that a page is open from the moment it opens, however long the browser takes.

mod support;

use game::purchases::Outcome;
use std::sync::mpsc::channel;
use std::time::Duration;
use store::{StoreAnswer, StoreBackend, StoreRequest};
use store_http::HttpStore;
use support::*;

const LONG: Duration = Duration::from_secs(5);

fn buy() -> StoreRequest {
    let product = "full".into();
    StoreRequest::Buy { product }
}

#[test]
fn the_sheet_shows_while_the_browser_is_still_opening_and_can_be_cancelled_then() {
    let server = Server::start();
    let (opening, opens) = channel();
    let (go_on, wait) = channel::<()>();
    let slow = move |_: &str| {
        opening.send(()).map_err(|e| e.to_string())?;
        wait.recv_timeout(LONG).map_err(|e| e.to_string())
    };
    let mut store = HttpStore::opening_with(server.config(), slow).unwrap();
    store.begin(buy());
    opens.recv_timeout(LONG).unwrap();
    assert!(store.sheet().is_some());
    store.choose(1);
    assert_eq!(store.sheet(), None);
    go_on.send(()).unwrap();
    let product = Some("full".into());
    let outcome = Outcome::Cancelled;
    assert_eq!(next(&mut store), StoreAnswer::Ended { product, outcome });
    assert_eq!(store.sheet(), None);
}

#[test]
fn the_sheet_goes_when_the_browser_does_not_open() {
    let server = Server::start();
    let (seen, sheets) = channel();
    let broken = move |_: &str| {
        seen.send(()).map_err(|e| e.to_string())?;
        Err("no browser".to_string())
    };
    let mut store = HttpStore::opening_with(server.config(), broken).unwrap();
    store.begin(buy());
    sheets.recv_timeout(LONG).unwrap();
    assert!(unavailable(&mut store).contains("no browser"));
    assert_eq!(store.sheet(), None);
}
