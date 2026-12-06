//! Each locale reports left-to-right or right-to-left text direction.

use locale::{Direction, Locale};

fn dir(tag: &str) -> Direction {
    Locale::parse(tag).unwrap().direction()
}

#[test]
fn latin_and_east_asian_languages_are_left_to_right() {
    for tag in [
        "en",
        "en-US",
        "es-419",
        "pt-BR",
        "fr",
        "de",
        "it",
        "ru",
        "pl",
        "cs",
        "hi-IN",
        "ja",
        "ko",
        "zh-Hant-TW",
    ] {
        assert_eq!(dir(tag), Direction::Ltr, "{tag}");
    }
}

#[test]
fn arabic_hebrew_persian_and_urdu_are_right_to_left() {
    for tag in ["ar", "ar-EG", "he", "he-IL", "fa", "fa-IR", "ur", "ur-PK"] {
        assert_eq!(dir(tag), Direction::Rtl, "{tag}");
    }
}

#[test]
fn a_script_can_decide_direction() {
    assert_eq!(dir("az-Arab"), Direction::Rtl);
    assert_eq!(dir("az-Latn"), Direction::Ltr);
    assert_eq!(dir("ku-Arab-IQ"), Direction::Rtl);
    assert_eq!(dir("sr-Latn"), Direction::Ltr);
}

#[test]
fn direction_is_available_as_a_method_and_a_flag() {
    assert!(Locale::parse("ar").unwrap().is_rtl());
    assert!(!Locale::parse("en").unwrap().is_rtl());
    assert!(Direction::Rtl.is_rtl());
    assert_eq!(Direction::Rtl.to_string(), "rtl");
    assert_eq!(Direction::Ltr.to_string(), "ltr");
}
