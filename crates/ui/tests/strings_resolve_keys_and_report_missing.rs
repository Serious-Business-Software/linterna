//! Fixed rule 14: `Strings::text` resolves raw text, keys with arguments (integers, text and nested keys) and
//! plurals along the locale's fallback chain; missing keys show `[missing: key]` and are reported once, format
//! errors show `[error: key]`, and a right-to-left locale is reported.

use game::widget::{Arg, TextRef, t, t_args};
use locale::{Catalog, Locale};
use ui::{Strings, UiWarning};

fn tag(s: &str) -> Locale {
    Locale::parse(s).unwrap()
}

fn catalog() -> Catalog {
    let mut c = Catalog::new(tag("en"));
    let en = r#"{
        "menu.play": "Play",
        "bag.gold": {"one": "{count} gold piece", "other": "{count} gold pieces"},
        "confirm.discard": "Throw away the {item}?",
        "item.potion": "Potion",
        "hello": "Hello, {name}"
    }"#;
    c.load(tag("en"), "en.json", en).unwrap();
    c.load(tag("es"), "es.json", r#"{"menu.play": "Jugar"}"#)
        .unwrap();
    c
}

#[test]
fn keys_resolve_with_arguments_and_plurals() {
    let c = catalog();
    let en = tag("en");
    let s = Strings::new(Some(&c), &en);
    assert_eq!(s.text(&TextRef::Raw("Ada".into())), "Ada");
    assert_eq!(s.text(&t("menu.play")), "Play");
    assert_eq!(
        s.text(&t_args("bag.gold", vec![("count", Arg::Int(1))])),
        "1 gold piece"
    );
    assert_eq!(
        s.text(&t_args("bag.gold", vec![("count", Arg::Int(1200))])),
        "1,200 gold pieces"
    );
    let who = t_args("hello", vec![("name", Arg::Text("Ada".into()))]);
    assert_eq!(s.text(&who), "Hello, Ada");
    let item = t_args("confirm.discard", vec![("item", Arg::Key("item.potion"))]);
    assert_eq!(s.text(&item), "Throw away the Potion?");
    assert!(s.missing().is_empty() && s.warnings().is_empty());
}

#[test]
fn a_regional_locale_falls_back_through_its_language() {
    let c = catalog();
    let mx = tag("es-MX");
    let s = Strings::new(Some(&c), &mx);
    assert_eq!(s.text(&t("menu.play")), "Jugar");
    assert_eq!(s.text(&t("item.potion")), "Potion");
    assert_eq!(s.locale(), &mx);
}

#[test]
fn missing_keys_and_format_errors_show_markers_and_report_once() {
    let c = catalog();
    let en = tag("en");
    let s = Strings::new(Some(&c), &en);
    assert_eq!(s.text(&t("menu.quit")), "[missing: menu.quit]");
    assert_eq!(s.text(&t("menu.quit")), "[missing: menu.quit]");
    assert_eq!(s.text(&t("hello")), "[error: hello]");
    let nested = t_args("confirm.discard", vec![("item", Arg::Key("item.axe"))]);
    assert_eq!(s.text(&nested), "Throw away the [missing: item.axe]?");
    assert_eq!(s.missing(), ["item.axe", "menu.quit"]);
    assert_eq!(s.errors(), ["hello"]);
    assert_eq!(
        s.warnings(),
        [
            UiWarning::MissingKey("item.axe".into()),
            UiWarning::MissingKey("menu.quit".into())
        ]
    );
    assert!(c.missing_keys().is_empty(), "the catalog records nothing");
    let none = Strings::new(None, &en);
    assert_eq!(none.text(&t("menu.play")), "[missing: menu.play]");
}

#[test]
fn right_to_left_locales_are_reported() {
    let c = catalog();
    let ar = tag("ar");
    let s = Strings::new(Some(&c), &ar);
    assert_eq!(s.text(&t("menu.play")), "Play");
    assert_eq!(s.warnings(), [UiWarning::RtlUnsupported(ar.clone())]);
}
