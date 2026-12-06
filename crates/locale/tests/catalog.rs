//! Fallback chains resolve the most specific table and report every missing key.

use locale::{Args, Catalog, Locale};
use std::collections::BTreeSet;

fn loc(tag: &str) -> Locale {
    Locale::parse(tag).unwrap()
}

fn chain(tag: &str, default: &str) -> Vec<String> {
    loc(tag)
        .fallback_chain(&loc(default))
        .into_iter()
        .map(|locale| locale.to_string())
        .collect()
}

#[test]
fn spanish_locales_try_latin_america_then_spanish() {
    assert_eq!(chain("es-MX", "en"), ["es-MX", "es-419", "es", "en"]);
    assert_eq!(chain("es-MX", "es"), ["es-MX", "es-419", "es"]);
    assert_eq!(chain("es-ES", "en"), ["es-ES", "es", "en"]);
    assert_eq!(chain("es-419", "en"), ["es-419", "es", "en"]);
}

#[test]
fn chinese_tries_the_script_then_the_default() {
    assert_eq!(chain("zh-TW", "en"), ["zh-TW", "zh-Hant", "en"]);
    assert_eq!(chain("zh-Hant-TW", "en"), ["zh-Hant-TW", "zh-Hant", "en"]);
    assert_eq!(chain("zh-CN", "en"), ["zh-CN", "zh-Hans", "en"]);
    assert_eq!(chain("zh", "en"), ["zh", "en"]);
}

#[test]
fn scripts_and_regions_drop_one_part_at_a_time() {
    assert_eq!(
        chain("sr-Latn-RS", "en"),
        ["sr-Latn-RS", "sr-Latn", "sr", "en"]
    );
    assert_eq!(chain("en-GB", "en"), ["en-GB", "en"]);
    assert_eq!(chain("en", "en"), ["en"]);
}

#[test]
fn a_catalog_uses_the_most_specific_table_then_the_default() {
    let mut catalog = Catalog::new(loc("en"));
    catalog
        .load(
            loc("en"),
            "en.json",
            r#"{"hello": "Hello", "only_en": "English"}"#,
        )
        .unwrap();
    catalog
        .load(
            loc("es"),
            "es.json",
            r#"{"hello": "Hola", "only_es": "Español"}"#,
        )
        .unwrap();
    catalog
        .load(
            loc("es-419"),
            "es-419.json",
            r#"{"hello": "Hola desde Latinoamérica", "only_419": "Latinoamérica"}"#,
        )
        .unwrap();

    let args = Args::new();
    assert_eq!(
        catalog.format(&loc("es-MX"), "hello", &args).unwrap(),
        "Hola desde Latinoamérica"
    );
    assert_eq!(
        catalog.format(&loc("es-MX"), "only_es", &args).unwrap(),
        "Español"
    );
    assert_eq!(
        catalog.format(&loc("es-MX"), "only_en", &args).unwrap(),
        "English"
    );
    assert_eq!(catalog.format(&loc("fr"), "hello", &args).unwrap(), "Hello");
}

#[test]
fn chinese_falls_back_through_its_script() {
    let mut catalog = Catalog::new(loc("en"));
    catalog
        .load(loc("en"), "en.json", r#"{"only_en": "English"}"#)
        .unwrap();
    catalog
        .load(
            loc("zh-Hant"),
            "zh-Hant.json",
            r#"{"hello": "你好", "only_hant": "繁體"}"#,
        )
        .unwrap();
    let args = Args::new();
    assert_eq!(
        catalog.format(&loc("zh-TW"), "hello", &args).unwrap(),
        "你好"
    );
    assert_eq!(
        catalog.format(&loc("zh-TW"), "only_hant", &args).unwrap(),
        "繁體"
    );
    assert_eq!(
        catalog
            .format(&loc("zh-Hant-HK"), "only_en", &args)
            .unwrap(),
        "English"
    );
}

#[test]
fn a_missing_key_returns_a_marker_and_is_reported() {
    let mut catalog = Catalog::new(loc("en"));
    catalog
        .load(loc("en"), "en.json", r#"{"hello": "Hello"}"#)
        .unwrap();
    catalog
        .load(loc("es"), "es.json", r#"{"hello": "Hola"}"#)
        .unwrap();
    let args = Args::new();

    assert_eq!(
        catalog
            .format(&loc("es-MX"), "profile.title", &args)
            .unwrap(),
        "[missing: profile.title]"
    );
    assert_eq!(
        catalog
            .format(&loc("es-MX"), "profile.name", &args)
            .unwrap(),
        "[missing: profile.name]"
    );
    assert_eq!(
        catalog
            .format(&loc("es-MX"), "profile.title", &args)
            .unwrap(),
        "[missing: profile.title]"
    );
    assert_eq!(
        catalog.missing_for(&loc("es-MX")),
        Some(&BTreeSet::from([
            "profile.name".to_owned(),
            "profile.title".to_owned()
        ]))
    );
    assert_eq!(catalog.missing_for(&loc("es")), None);
    assert_eq!(catalog.missing_for(&loc("en")), None);
    assert_eq!(
        catalog
            .missing_keys()
            .keys()
            .map(ToString::to_string)
            .collect::<Vec<_>>(),
        ["es-MX"]
    );
}

#[test]
fn a_catalog_merges_several_files_per_locale() {
    let mut catalog = Catalog::new(loc("en"));
    catalog.load(loc("en"), "a.json", r#"{"a": "A"}"#).unwrap();
    catalog.load(loc("en"), "b.json", r#"{"b": "B"}"#).unwrap();
    let args = Args::new();
    assert_eq!(catalog.format(&loc("en"), "a", &args).unwrap(), "A");
    assert_eq!(catalog.format(&loc("en"), "b", &args).unwrap(), "B");
}

#[test]
fn a_catalog_keeps_the_table_locale_for_plural_rules() {
    let mut catalog = Catalog::new(loc("en"));
    catalog
        .load(
            loc("pt"),
            "pt.json",
            r#"{"files": {"one": "{count} ficheiro", "many": "{count} de ficheiros", "other": "{count} ficheiros"}}"#,
        )
        .unwrap();
    let args = Args::new().with("count", 0);
    assert_eq!(
        catalog.format(&loc("pt-BR"), "files", &args).unwrap(),
        "0 ficheiros"
    );
}
