//! The messages a platform's store code and the engine exchange (HS-13a, conformance test 12): every request has one
//! JSON form, recorded answers parse to what they say, unknown fields are ignored and anything else is
//! `Unavailable`, never a panic.

use game::purchases::{Outcome, Product};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use store::bridge::{BridgeStore, Link};
use store::{Listing, StoreAnswer, StoreBackend, StoreRequest, TransactionId};

static PRODUCTS: [Product; 2] = [
    Product::unlock("full_game", "Full game", "Every level."),
    Product::consumable("gems_100", "100 gems", "Spend them."),
];

#[derive(Clone, Default)]
struct Wire {
    sent: Arc<Mutex<Vec<String>>>,
    coming: Arc<Mutex<VecDeque<String>>>,
}

impl Link for Wire {
    fn name(&self) -> &'static str {
        "app-store"
    }

    fn send(&mut self, message: String) {
        self.sent.lock().unwrap().push(message);
    }

    fn receive(&mut self) -> Option<String> {
        self.coming.lock().unwrap().pop_front()
    }
}

fn heard(message: &str) -> StoreAnswer {
    let wire = Wire::default();
    wire.coming.lock().unwrap().push_back(message.into());
    BridgeStore::new(wire).poll().unwrap()
}

#[test]
fn every_request_has_one_json_form() {
    let wire = Wire::default();
    let mut store = BridgeStore::new(wire.clone());
    assert_eq!(store.id(), "app-store");
    for request in [
        StoreRequest::Products(&PRODUCTS),
        StoreRequest::Refresh,
        StoreRequest::Buy {
            product: "full_game".into(),
        },
        StoreRequest::Restore,
        StoreRequest::Manage,
        StoreRequest::Finish(TransactionId("7-9".into())),
    ] {
        store.begin(request);
    }
    let sent = wire.sent.lock().unwrap().clone();
    assert_eq!(
        sent,
        [
            r#"{"products":["full_game","gems_100"]}"#,
            r#""refresh""#,
            r#"{"buy":"full_game"}"#,
            r#""restore""#,
            r#""manage""#,
            r#"{"finish":"7-9"}"#,
        ]
    );
    assert_eq!(store.poll(), None);
}

#[test]
fn recorded_answers_parse_to_what_they_say() {
    let listing = |product: &str, title: &str, price: &str| Listing {
        product: product.into(),
        title: title.into(),
        price: price.into(),
    };
    assert_eq!(
        heard(
            r#"{"products":[{"product":"full_game","title":"Full game","price":"$4.99","new":1}]}"#
        ),
        StoreAnswer::Products(vec![listing("full_game", "Full game", "$4.99")])
    );
    assert_eq!(
        heard(r#"{"owned":["full_game"]}"#),
        StoreAnswer::Owned(vec!["full_game".into()])
    );
    let bought = |quantity| StoreAnswer::Bought {
        product: "gems_100".into(),
        transaction: TransactionId("42".into()),
        quantity,
    };
    assert_eq!(
        heard(r#"{"bought":{"product":"gems_100","transaction":"42","quantity":3}}"#),
        bought(3)
    );
    assert_eq!(
        heard(r#"{"bought":{"product":"gems_100","transaction":"42"}}"#),
        bought(1)
    );
    assert_eq!(
        heard(r#"{"finished":"42"}"#),
        StoreAnswer::Finished(TransactionId("42".into()))
    );
    assert_eq!(
        heard(r#"{"refunded":"42"}"#),
        StoreAnswer::Refunded(TransactionId("42".into()))
    );
    assert_eq!(
        heard(r#"{"unavailable":"offline"}"#),
        StoreAnswer::Unavailable("offline".into())
    );
}

#[test]
fn each_outcome_has_a_name_and_a_restore_has_no_product() {
    for (name, outcome) in [
        ("purchased", Outcome::Purchased),
        ("restored", Outcome::Restored),
        ("nothing_to_restore", Outcome::NothingToRestore),
        ("cancelled", Outcome::Cancelled),
        ("pending", Outcome::Pending),
        ("failed", Outcome::Failed),
        ("unavailable", Outcome::Unavailable),
    ] {
        let message = format!(r#"{{"ended":{{"product":"full_game","outcome":"{name}"}}}}"#);
        let product = Some("full_game".into());
        assert_eq!(heard(&message), StoreAnswer::Ended { product, outcome });
    }
    assert_eq!(
        heard(r#"{"ended":{"outcome":"restored"}}"#),
        StoreAnswer::Ended {
            product: None,
            outcome: Outcome::Restored
        }
    );
}

#[test]
fn a_message_that_cannot_be_read_is_unavailable() {
    for message in [
        "",
        "not json",
        "[1]",
        r#"{"surprise":1}"#,
        r#"{"ended":{"outcome":"perhaps"}}"#,
        r#"{"bought":{"product":"gems_100"}}"#,
    ] {
        let answer = heard(message);
        assert!(
            matches!(&answer, StoreAnswer::Unavailable(why) if why.contains("message")),
            "{message:?} gave {answer:?}"
        );
    }
}
