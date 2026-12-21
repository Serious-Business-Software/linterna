//! A `SignalBook` keeps the last value of every state signal, so a game that starts or loads now can be told what it
//! missed, in an order it can trust.

use game::signal::SignalBook;
use game::{Signal, SignalKind, StateHasher};

const STATUS: SignalKind = SignalKind::status("test.status");
const OWNED: SignalKind = SignalKind::state("test.owned");
const RESULT: SignalKind = SignalKind::once("test.result");

fn say(kind: SignalKind, id: u32, value: i64) -> Signal {
    Signal { kind, id, value }
}

fn book(signals: &[Signal]) -> SignalBook {
    let mut book = SignalBook::default();
    signals.iter().for_each(|s| book.note(*s));
    book
}

fn hash(book: &SignalBook) -> String {
    let mut h = StateHasher::new();
    book.hash_into(&mut h);
    h.finish().to_hex()
}

#[test]
fn only_state_is_kept_and_only_its_last_value() {
    let book = book(&[
        say(OWNED, 2, 1),
        say(RESULT, 0, 9),
        say(OWNED, 0, 4),
        say(OWNED, 2, 3),
    ]);
    assert_eq!(book.get(OWNED, 2), Some(3));
    assert_eq!(book.get(OWNED, 0), Some(4));
    assert_eq!(book.get(OWNED, 1), None);
    assert_eq!(book.get(RESULT, 0), None);
}

#[test]
fn retelling_starts_over_then_gives_the_state_then_the_status() {
    let book = book(&[
        say(STATUS, 0, 0),
        say(OWNED, 1, 5),
        say(STATUS, 0, 1),
        say(OWNED, 0, 4),
    ]);
    assert_eq!(
        book.retell().collect::<Vec<_>>(),
        [
            say(STATUS, 0, 0),
            say(OWNED, 0, 4),
            say(OWNED, 1, 5),
            say(STATUS, 0, 1),
        ]
    );
}

#[test]
fn a_status_that_is_still_starting_is_told_once() {
    let book = book(&[say(STATUS, 0, 0)]);
    assert_eq!(book.retell().collect::<Vec<_>>(), [say(STATUS, 0, 0)]);
}

#[test]
fn an_empty_book_changes_no_hash_and_the_order_of_hearing_does_not_matter() {
    assert!(SignalBook::default().is_empty());
    assert_eq!(
        hash(&SignalBook::default()),
        StateHasher::new().finish().to_hex()
    );
    let one = book(&[say(OWNED, 0, 4), say(STATUS, 0, 1)]);
    let other = book(&[say(STATUS, 0, 1), say(OWNED, 0, 4)]);
    assert_eq!(hash(&one), hash(&other));
    let high = book(&[say(OWNED, 0, 4 + (1 << 32)), say(STATUS, 0, 1)]);
    assert_ne!(hash(&one), hash(&high));
}
