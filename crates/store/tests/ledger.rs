//! The ledger is what makes a purchase arrive exactly once: it remembers every transaction by the store's own id,
//! what is owned, and how many of each consumable were bought, refunded and spent.

use game::purchases::{Period, Product};
use game::save::{MemoryStore, SaveStore};
use store::{Ledger, TransactionId};

const FULL: Product = Product::unlock("full", "", "");
const CLUB: Product = Product::subscription("club", "club", Period::Month, "", "");
const DAY: u64 = 24 * 60 * 60 * 1000;
/// Some time after 1970.
const NOW: u64 = 1_000 * DAY;

fn id(name: &str) -> TransactionId {
    TransactionId(name.into())
}

fn reload(ledger: &Ledger) -> Ledger {
    let mut slots = MemoryStore::default();
    ledger.save(&mut slots, "game").unwrap();
    let (loaded, problem) = Ledger::load(&mut slots, "game");
    assert_eq!(problem, None);
    assert_eq!(&loaded, ledger);
    loaded
}

#[test]
fn the_same_transaction_counts_once_also_after_a_restart() {
    let mut ledger = Ledger::default();
    assert!(ledger.bought("gems", &id("t1"), 100, NOW));
    assert!(!ledger.bought("gems", &id("t1"), 100, NOW));
    let mut ledger = reload(&ledger);
    assert!(!ledger.bought("gems", &id("t1"), 100, NOW));
    assert_eq!(ledger.balance("gems"), 100);
    assert!(ledger.bought("gems", &id("t2"), 100, NOW));
    assert_eq!(ledger.balance("gems"), 200);
}

#[test]
fn a_refund_takes_back_what_was_bought_once_and_never_below_zero() {
    let mut ledger = Ledger::default();
    ledger.bought("gems", &id("t1"), 100, NOW);
    ledger.bought("gems", &id("t2"), 50, NOW);
    assert_eq!(ledger.spend("gems", 120), 30);
    assert!(ledger.refunded(&id("t1")));
    assert!(!ledger.refunded(&id("t1")));
    assert_eq!(ledger.balance("gems"), 0);
    assert_eq!(ledger.spend("gems", 5), 0, "there is nothing to spend");
    ledger.bought("gems", &id("t3"), 100, NOW);
    assert_eq!(ledger.balance("gems"), 30, "20 were spent and paid back");
}

#[test]
fn a_refund_heard_before_its_purchase_still_holds() {
    let mut ledger = Ledger::default();
    assert!(ledger.refunded(&id("t1")));
    assert!(!ledger.bought("full", &id("t1"), 1, NOW));
    assert!(!ledger.owns(&FULL, NOW));
}

#[test]
fn a_transaction_stays_unfinished_until_the_store_confirms_it() {
    let mut ledger = Ledger::default();
    ledger.bought("full", &id("t1"), 1, NOW);
    ledger.bought("gems", &id("t2"), 1, NOW);
    ledger.finished(&id("t1"));
    let ledger = reload(&ledger);
    assert_eq!(ledger.unfinished().collect::<Vec<_>>(), [&id("t2")]);
}

#[test]
fn the_stores_list_replaces_what_is_owned_but_not_a_purchase_it_has_not_confirmed() {
    let mut ledger = Ledger::default();
    ledger.set_owned(vec!["full".into(), "old".into()], NOW);
    ledger.bought("club", &id("t1"), 1, NOW);
    ledger.set_owned(vec!["full".into()], NOW);
    assert!(ledger.owns(&FULL, NOW) && ledger.owns(&CLUB, NOW));
    ledger.finished(&id("t1"));
    ledger.set_owned(vec![], NOW);
    assert!(!ledger.owns(&FULL, NOW) && !ledger.owns(&CLUB, NOW));
}

#[test]
fn a_refund_takes_back_an_unlock() {
    let mut ledger = Ledger::default();
    ledger.bought("full", &id("t1"), 1, NOW);
    ledger.finished(&id("t1"));
    assert!(ledger.owns(&FULL, NOW));
    ledger.refunded(&id("t1"));
    assert!(!ledger.owns(&FULL, NOW));
    ledger.bought("full", &id("t2"), 1, NOW);
    ledger.refunded(&id("t1"));
    assert!(
        ledger.owns(&FULL, NOW),
        "bought again: the old refund is old news"
    );
}

#[test]
fn offline_an_unlock_lasts_and_a_subscription_lasts_thirty_days() {
    let mut ledger = Ledger::default();
    ledger.set_owned(vec!["full".into(), "club".into()], NOW);
    assert!(ledger.owns(&CLUB, NOW + 30 * DAY));
    assert!(!ledger.owns(&CLUB, NOW + 31 * DAY));
    assert!(ledger.owns(&FULL, NOW + 3000 * DAY));
    ledger.set_owned(vec!["club".into()], NOW + 40 * DAY);
    assert!(ledger.owns(&CLUB, NOW + 60 * DAY));
}

#[test]
fn a_damaged_ledger_is_set_aside_and_never_overwritten() {
    let mut slots = MemoryStore::default();
    let slot = Ledger::slot("My Game!");
    assert_eq!(slot, "linterna-store-My_Game_");
    let mut ledger = Ledger::default();
    ledger.bought("full", &id("t1"), 1, NOW);
    ledger.save(&mut slots, "My Game!").unwrap();
    let sound = slots.read(&slot).unwrap().unwrap();

    for (n, damaged) in [sound.replace("full", "gems"), "{".into()]
        .iter()
        .enumerate()
    {
        slots.write(&slot, damaged).unwrap();
        let (loaded, problem) = Ledger::load(&mut slots, "My Game!");
        assert_eq!(loaded, Ledger::default());
        assert!(problem.unwrap().contains("set aside"));
        assert_eq!(slots.read(&slot).unwrap(), None);
        let aside = format!("{slot}-unreadable{}", if n == 0 { "" } else { "-2" });
        assert_eq!(slots.read(&aside).unwrap().as_ref(), Some(damaged));
    }
}
