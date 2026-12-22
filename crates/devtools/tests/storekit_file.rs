//! `cargo xtask store`: the `.storekit` file Xcode tests purchases with, and the list of what is left to enter in
//! App Store Connect, both written from a game's product list (HS-15b).

use devtools::storekit::{Sold, checklist, storekit_file};
use serde_json::{Value, json};

fn products() -> Vec<Sold> {
    serde_json::from_value(json!([
        {"id": "full", "title": "Full game", "about": "Every level.", "kind": "unlock",
         "group": null, "period": null, "test_price": "$4.99", "retired": false},
        {"id": "gems", "title": "Gems", "about": "Spend them.", "kind": "consumable",
         "group": null, "period": null, "test_price": "0.99", "retired": false},
        {"id": "club_month", "title": "Club", "about": "Monthly.", "kind": "subscription",
         "group": "club", "period": "month", "test_price": "$1.99", "retired": false},
        {"id": "club_year", "title": "Club year", "about": "Yearly.", "kind": "subscription",
         "group": "club", "period": "half_year", "test_price": "$9.99", "retired": true},
    ]))
    .unwrap()
}

#[test]
fn the_file_holds_every_product_as_xcode_writes_them() {
    let file: Value = serde_json::from_str(&storekit_file(&products()).unwrap()).unwrap();
    assert_eq!(file["version"], json!({"major": 2, "minor": 0}));
    let once = file["products"].as_array().unwrap();
    assert_eq!(once.len(), 2);
    assert_eq!(once[0]["productID"], "full");
    assert_eq!(once[0]["type"], "NonConsumable");
    assert_eq!(once[0]["displayPrice"], "4.99");
    assert_eq!(once[0]["localizations"][0]["displayName"], "Full game");
    assert_eq!(once[1]["type"], "Consumable");

    let groups = file["subscriptionGroups"].as_array().unwrap();
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0]["name"], "club");
    let subscriptions = groups[0]["subscriptions"].as_array().unwrap();
    assert_eq!(subscriptions.len(), 2);
    assert_eq!(subscriptions[0]["recurringSubscriptionPeriod"], "P1M");
    assert_eq!(subscriptions[1]["recurringSubscriptionPeriod"], "P6M");
    assert_eq!(subscriptions[0]["subscriptionGroupID"], groups[0]["id"]);
    // Xcode's test store lists nothing from a file with a null offer.
    assert!(subscriptions[0].get("introductoryOffer").is_none());
    let ids: Vec<&Value> = once
        .iter()
        .chain(subscriptions)
        .map(|p| &p["internalID"])
        .collect();
    for (at, id) in ids.iter().enumerate() {
        assert!(!ids[..at].contains(id), "{ids:?}");
    }
}

#[test]
fn a_price_that_is_not_a_number_is_refused_by_name() {
    let mut products = products();
    products[0].test_price = "free".into();
    let why = storekit_file(&products).unwrap_err().to_string();
    assert!(why.contains("full"), "{why}");
}

#[test]
fn the_checklist_names_each_product_still_sold_and_what_to_enter() {
    let text = checklist("dev.seriousbusiness.Shop", &products());
    for part in [
        "dev.seriousbusiness.Shop",
        "full (Non-Consumable): \"Full game\", \"Every level.\"",
        "gems (Consumable)",
        "club_month (Auto-Renewable Subscription, group club, 1 month)",
        "In-App Purchase capability",
        "Nothing was created",
    ] {
        assert!(text.contains(part), "{part} is missing from:\n{text}");
    }
    assert!(
        !text.contains("club_year"),
        "a retired product is not entered:\n{text}"
    );
}
