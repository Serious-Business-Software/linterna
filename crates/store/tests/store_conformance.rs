//! The suites every service and every store adapter must pass, run on the pretend store, and on stores that break one
//! rule each.

mod support;

use game::purchases::{self, Outcome};
use game::save::MemoryStore;
use services::conformance as services_conformance;
use std::time::Duration;
use store::{
    NoStore, StoreAnswer, StoreBackend, StoreRequest, StoreService, TestStore, TransactionId,
    conformance,
};
use support::PRODUCTS;

const SOON: Duration = Duration::from_millis(50);

/// The pretend store with one habit a store must not have.
struct Broken {
    store: TestStore,
    habit: Habit,
}

#[derive(Clone, Copy, PartialEq)]
enum Habit {
    None,
    /// Gives every delivery of a purchase a new name.
    RenamesPurchases,
    /// Never confirms that a purchase is finished.
    IgnoresFinish,
    /// Sells what the player cancelled.
    HearsNoCancel,
    /// Has no price for anything.
    HidesPrices,
}

impl StoreBackend for Broken {
    fn id(&self) -> String {
        "broken".into()
    }

    fn begin(&mut self, request: StoreRequest) {
        let finish = matches!(request, StoreRequest::Finish(_));
        if !(finish && self.habit == Habit::IgnoresFinish) {
            self.store.begin(request);
        }
    }

    fn poll(&mut self) -> Option<StoreAnswer> {
        let mut answer = self.store.poll()?;
        match (&mut answer, self.habit) {
            (StoreAnswer::Bought { transaction, .. }, Habit::RenamesPurchases) => {
                let now = std::time::SystemTime::now();
                *transaction = TransactionId(format!("{now:?}"));
            }
            (StoreAnswer::Products(listings), Habit::HidesPrices) => {
                listings.iter_mut().for_each(|l| l.price.clear());
            }
            _ => {}
        }
        Some(answer)
    }
}

fn run(habit: Habit) -> Result<(), String> {
    let store = TestStore::new();
    let player = store.clone();
    conformance::check(
        &PRODUCTS,
        SOON,
        || Broken {
            store: store.clone(),
            habit,
        },
        |outcome| {
            player.answer(if habit == Habit::HearsNoCancel {
                Outcome::Purchased
            } else {
                outcome
            })
        },
    )
}

#[test]
fn the_pretend_store_keeps_every_rule() {
    run(Habit::None).unwrap();
}

#[test]
fn a_store_that_breaks_a_rule_is_told_which() {
    for (habit, rule) in [
        (Habit::RenamesPurchases, "same transaction"),
        (Habit::IgnoresFinish, "Finished"),
        (Habit::HearsNoCancel, "Cancelled"),
        (Habit::HidesPrices, "price"),
    ] {
        let why = run(habit).unwrap_err();
        assert!(why.contains(rule), "{why}");
    }
}

#[test]
fn the_store_service_keeps_the_rules_of_every_service() {
    let asks = [
        (purchases::BUY, 0, 0),
        (purchases::BUY, 1, 0),
        (purchases::SPEND, 1, 1),
        (purchases::RESTORE, 0, 0),
        (purchases::MANAGE, 0, 0),
        (purchases::BUY, 99, 0),
    ];
    let store = TestStore::new().answering(Outcome::Purchased);
    let service = |backend: Box<dyn StoreBackend>| {
        StoreService::new("game", &PRODUCTS, backend, MemoryStore::default())
    };
    let book = services_conformance::check(|| Box::new(service(Box::new(store))), &asks).unwrap();
    assert_eq!(book.get(purchases::OWNED, 0), Some(1));
    assert_eq!(book.get(purchases::STATUS, 0), Some(1));
    let book = services_conformance::check(|| Box::new(service(Box::new(NoStore))), &asks).unwrap();
    assert_eq!(book.get(purchases::STATUS, 0), Some(2));
}
