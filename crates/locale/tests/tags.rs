//! BCP 47 tags parse case-insensitively and print in canonical case.

use locale::{Locale, TagError};
use std::str::FromStr;

#[test]
fn simple_tags_are_lowercase() {
    assert_eq!(Locale::parse("EN").unwrap().to_string(), "en");
    assert_eq!(Locale::parse("sr").unwrap().language(), "sr");
    assert_eq!(Locale::from_str("ES-419").unwrap().to_string(), "es-419");
}

#[test]
fn script_is_titlecase_and_region_is_uppercase() {
    assert_eq!(
        Locale::parse("zh-hant-tw").unwrap().to_string(),
        "zh-Hant-TW"
    );
    assert_eq!(Locale::parse("SR-LATN").unwrap().to_string(), "sr-Latn");
    assert_eq!(Locale::parse("PT-br").unwrap().to_string(), "pt-BR");
}

#[test]
fn parts_are_exposed_separately() {
    let loc = Locale::parse("zh-Hant-TW").unwrap();
    assert_eq!(loc.language(), "zh");
    assert_eq!(loc.script(), Some("Hant"));
    assert_eq!(loc.region(), Some("TW"));
    let plain = Locale::parse("en").unwrap();
    assert_eq!(plain.script(), None);
    assert_eq!(plain.region(), None);
}

#[test]
fn empty_and_malformed_tags_are_rejected() {
    assert_eq!(Locale::parse(""), Err(TagError::Empty));
    assert!(matches!(
        Locale::parse("e"),
        Err(TagError::InvalidLanguage(_))
    ));
    assert!(matches!(
        Locale::parse("english"),
        Err(TagError::InvalidLanguage(_))
    ));
    assert!(matches!(
        Locale::parse("en-12"),
        Err(TagError::InvalidRegion(_))
    ));
    assert!(matches!(
        Locale::parse("en-Latn-US-extra"),
        Err(TagError::UnexpectedSubtag(_))
    ));
    assert!(matches!(
        Locale::parse("en--US"),
        Err(TagError::InvalidRegion(_))
    ));
}

#[test]
fn a_tag_round_trips_through_serde() {
    let loc = Locale::parse("pt-br").unwrap();
    let json = serde_json::to_string(&loc).unwrap();
    assert_eq!(json, "\"pt-BR\"");
    assert_eq!(serde_json::from_str::<Locale>(&json).unwrap(), loc);
    assert!(serde_json::from_str::<Locale>("\"not a tag\"").is_err());
}
