//! `Catalog::lookup` formats along the fallback chain like `format`, through a shared reference, and records
//! nothing for a missing key.

use locale::{Args, Catalog, Locale};

fn tag(s: &str) -> Locale {
    Locale::parse(s).unwrap()
}

fn catalog() -> Catalog {
    let mut c = Catalog::new(tag("en"));
    c.load(
        tag("en"),
        "en.json",
        r#"{"hi": "Hello, {name}", "only.en": "English"}"#,
    )
    .unwrap();
    c.load(tag("es"), "es.json", r#"{"hi": "Hola, {name}"}"#)
        .unwrap();
    c
}

#[test]
fn lookup_follows_the_fallback_chain() {
    let c = catalog();
    let args = Args::new().with("name", "Ada");
    let shared: &Catalog = &c;
    let found = shared.lookup(&tag("es-MX"), "hi", &args);
    assert_eq!(found, Some(Ok("Hola, Ada".to_string())));
    let english = shared.lookup(&tag("es-MX"), "only.en", &Args::new());
    assert_eq!(english, Some(Ok("English".to_string())));
    assert!(
        shared
            .lookup(&tag("en"), "hi", &Args::new())
            .unwrap()
            .is_err()
    );
}

#[test]
fn a_missing_key_is_none_and_not_recorded() {
    let mut c = catalog();
    assert_eq!(c.lookup(&tag("es"), "nope", &Args::new()), None);
    assert!(c.missing_keys().is_empty());
    c.format(&tag("es"), "nope", &Args::new()).unwrap();
    assert_eq!(c.missing_keys().len(), 1);
}
