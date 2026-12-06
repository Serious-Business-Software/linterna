//! CLDR's plain `pt` rules are the Brazilian ones (0 and 1 are `one`); only `pt-PT` uses `one` for exactly 1.
//! Other regions without their own rule, such as `pt-AO`, follow plain `pt`.

use locale::{Locale, PluralCategory, plural_category};

fn category(tag: &str, n: i64) -> PluralCategory {
    plural_category(&Locale::parse(tag).unwrap(), n)
}

#[test]
fn plain_portuguese_treats_zero_and_one_as_one() {
    for tag in ["pt", "pt-BR", "pt-AO"] {
        assert_eq!(category(tag, 0), PluralCategory::One, "{tag}");
        assert_eq!(category(tag, 1), PluralCategory::One, "{tag}");
        assert_eq!(category(tag, 2), PluralCategory::Other, "{tag}");
        assert_eq!(category(tag, 1_000_000), PluralCategory::Many, "{tag}");
    }
}

#[test]
fn european_portuguese_treats_only_one_as_one() {
    assert_eq!(category("pt-PT", 0), PluralCategory::Other);
    assert_eq!(category("pt-PT", 1), PluralCategory::One);
    assert_eq!(category("pt-PT", 2), PluralCategory::Other);
    assert_eq!(category("pt-PT", 1_000_000), PluralCategory::Many);
}
