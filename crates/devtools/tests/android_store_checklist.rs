//! What `cargo xtask store` says is left to enter in Play Console (GS-22).

use devtools::storekit::{Sold, play_checklist};

#[test]
fn it_names_each_product_still_sold_and_what_to_enter() {
    let sold = |id: &str, kind: &str, period: Option<&str>, retired: bool| Sold {
        id: id.into(),
        title: "Full game".into(),
        about: "Every level.".into(),
        kind: kind.into(),
        group: period.map(|_| "club".into()),
        period: period.map(Into::into),
        test_price: "$4.99".into(),
        retired,
    };
    let text = play_checklist(
        "dev.example.shop",
        &[
            sold("full", "unlock", None, false),
            sold("gems", "consumable", None, false),
            sold("club_month", "subscription", Some("month"), false),
            sold("club_year", "subscription", Some("year"), true),
        ],
    );
    for part in [
        "dev.example.shop",
        "  full (One-time product with one purchase option, Buy): \"Full game\", \"Every level.\"\n",
        "  gems (One-time product",
        "  club_month (Subscription with one auto-renewing base plan, 1 month)",
        "license testers",
        "Nothing was created",
    ] {
        assert!(text.contains(part), "{part} is missing from:\n{text}");
    }
    assert!(!text.contains("club_year"), "{text}");
}
