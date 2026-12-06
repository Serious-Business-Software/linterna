//! Integers and fixed-point values use each locale's grouping and decimal separators.

use fixed::Fx;
use locale::{Locale, format_fx, format_integer};

fn number(tag: &str, value: i64) -> String {
    format_integer(&Locale::parse(tag).unwrap(), value)
}

fn fixed(tag: &str, text: &str, decimals: u32) -> String {
    format_fx(
        &Locale::parse(tag).unwrap(),
        Fx::parse(text).unwrap(),
        decimals,
    )
}

#[test]
fn english_groups_thousands_with_commas() {
    assert_eq!(number("en", 0), "0");
    assert_eq!(number("en", 999), "999");
    assert_eq!(number("en", 1_000), "1,000");
    assert_eq!(number("en", 1_234), "1,234");
    assert_eq!(number("en", 1_234_567), "1,234,567");
    assert_eq!(number("en", -1_234_567), "-1,234,567");
    assert_eq!(number("en", i64::MIN), "-9,223,372,036,854,775,808");
}

#[test]
fn german_swaps_the_separators() {
    assert_eq!(number("de", 1_234), "1.234");
    assert_eq!(number("de", 1_234_567), "1.234.567");
    assert_eq!(fixed("de", "1234.5", 1), "1.234,5");
}

#[test]
fn french_uses_a_narrow_no_break_space() {
    assert_eq!(number("fr", 1_234), "1\u{202f}234");
    assert_eq!(number("fr", 1_234_567), "1\u{202f}234\u{202f}567");
    assert_eq!(fixed("fr", "1234.5", 1), "1\u{202f}234,5");
}

#[test]
fn hindi_uses_indian_grouping() {
    assert_eq!(number("hi-IN", 1_000), "1,000");
    assert_eq!(number("hi-IN", 12_345), "12,345");
    assert_eq!(number("hi-IN", 100_000), "1,00,000");
    assert_eq!(number("hi-IN", 1_234_567), "12,34,567");
    assert_eq!(number("hi-IN", 1_234_567_890), "1,23,45,67,890");
}

#[test]
fn fixed_point_rounds_to_the_requested_decimals() {
    assert_eq!(fixed("en", "1234.5", 1), "1,234.5");
    assert_eq!(fixed("en", "0.25", 1), "0.3");
    assert_eq!(fixed("en", "-0.25", 1), "-0.3");
    assert_eq!(fixed("en", "0.25", 2), "0.25");
    assert_eq!(fixed("en", "0.25", 3), "0.250");
    assert_eq!(fixed("en", "1234.5", 0), "1,235");
    assert_eq!(fixed("en", "0", 2), "0.00");
}

#[test]
fn other_locales_keep_their_own_separators() {
    assert_eq!(fixed("pt-BR", "1234.5", 1), "1.234,5");
    assert_eq!(fixed("es", "1234.5", 1), "1.234,5");
    assert_eq!(fixed("ru", "1234.5", 1), "1\u{a0}234,5");
    assert_eq!(number("ja", 1_234_567), "1,234,567");
}
