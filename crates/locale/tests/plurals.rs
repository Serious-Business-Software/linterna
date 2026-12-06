//! Cardinal plural rules follow CLDR at the boundary numbers for every required language.

use locale::{Locale, PluralCategory::*, plural_categories, plural_category};

fn cat(tag: &str, count: i64) -> locale::PluralCategory {
    plural_category(&Locale::parse(tag).unwrap(), count)
}

#[test]
fn english_uses_one_only_for_one() {
    assert_eq!(cat("en", 0), Other);
    assert_eq!(cat("en", 1), One);
    assert_eq!(cat("en", 2), Other);
    assert_eq!(cat("en", 11), Other);
    assert_eq!(cat("en", -1), One);
    assert_eq!(
        plural_categories(&Locale::parse("en-US").unwrap()),
        &[One, Other]
    );
}

#[test]
fn spanish_french_german_and_italian_match_their_categories() {
    assert_eq!(cat("es", 0), Other);
    assert_eq!(cat("es", 1), One);
    assert_eq!(cat("es", 2), Other);
    assert_eq!(cat("es-419", 1_000_000), Many);

    assert_eq!(cat("fr", 0), One);
    assert_eq!(cat("fr", 1), One);
    assert_eq!(cat("fr", 2), Other);
    assert_eq!(cat("fr", 1_000_000), Many);

    assert_eq!(cat("de", 0), Other);
    assert_eq!(cat("de", 1), One);
    assert_eq!(cat("de", 2), Other);

    assert_eq!(cat("it", 0), Other);
    assert_eq!(cat("it", 1), One);
    assert_eq!(cat("it", 2), Other);
    assert_eq!(cat("it", 1_000_000), Many);
}

#[test]
fn european_and_brazilian_portuguese_differ_at_zero() {
    assert_eq!(cat("pt", 0), Other);
    assert_eq!(cat("pt", 1), One);
    assert_eq!(cat("pt", 2), Other);
    assert_eq!(cat("pt-PT", 0), Other);

    assert_eq!(cat("pt-BR", 0), One);
    assert_eq!(cat("pt-BR", 1), One);
    assert_eq!(cat("pt-BR", 2), Other);
    assert_eq!(cat("pt", 1_000_000), Many);
    assert_eq!(cat("pt-BR", 1_000_000), Many);
}

#[test]
fn russian_boundaries() {
    for (n, expected) in [
        (0, Many),
        (1, One),
        (2, Few),
        (4, Few),
        (5, Many),
        (11, Many),
        (12, Many),
        (14, Many),
        (21, One),
        (22, Few),
        (25, Many),
        (101, One),
        (111, Many),
    ] {
        assert_eq!(cat("ru", n), expected, "ru {n}");
    }
}

#[test]
fn polish_boundaries() {
    for (n, expected) in [
        (0, Many),
        (1, One),
        (2, Few),
        (4, Few),
        (5, Many),
        (11, Many),
        (12, Many),
        (21, Many),
        (22, Few),
        (25, Many),
        (112, Many),
    ] {
        assert_eq!(cat("pl", n), expected, "pl {n}");
    }
}

#[test]
fn czech_boundaries() {
    for (n, expected) in [
        (0, Other),
        (1, One),
        (2, Few),
        (4, Few),
        (5, Other),
        (11, Other),
        (21, Other),
    ] {
        assert_eq!(cat("cs", n), expected, "cs {n}");
    }
}

#[test]
fn arabic_boundaries() {
    for (n, expected) in [
        (0, Zero),
        (1, One),
        (2, Two),
        (3, Few),
        (10, Few),
        (11, Many),
        (99, Many),
        (100, Other),
        (101, Other),
        (102, Other),
        (103, Few),
        (110, Few),
        (111, Many),
        (200, Other),
        (201, Other),
        (203, Few),
    ] {
        assert_eq!(cat("ar", n), expected, "ar {n}");
    }
}

#[test]
fn east_asian_languages_have_only_other() {
    for tag in ["ja", "ko", "zh", "zh-Hant-TW"] {
        assert_eq!(plural_categories(&Locale::parse(tag).unwrap()), &[Other]);
        for n in [0, 1, 2, 5, 11, 100] {
            assert_eq!(cat(tag, n), Other, "{tag} {n}");
        }
    }
}

#[test]
fn unknown_languages_use_the_simple_one_other_rule() {
    assert_eq!(
        plural_categories(&Locale::parse("tlh").unwrap()),
        &[One, Other]
    );
    assert_eq!(cat("tlh", 1), One);
    assert_eq!(cat("tlh", 0), Other);
}
