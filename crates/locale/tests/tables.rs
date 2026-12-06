//! String tables load from JSON, merge across files and reject bad data by file and key.

use locale::{Locale, Message, StringTable, TableError};

fn en() -> Locale {
    Locale::parse("en").unwrap()
}

fn table(json: &str) -> Result<StringTable, TableError> {
    StringTable::from_json(en(), "en.json", json)
}

#[test]
fn text_and_plural_messages_load() {
    let t = table(
        r#"{
            "greeting": "Hello {name}",
            "files": { "one": "{count} file", "other": "{count} files" }
        }"#,
    )
    .unwrap();
    assert_eq!(t.locale(), &en());
    assert_eq!(
        t.get("greeting").and_then(Message::as_text),
        Some("Hello {name}")
    );
    let forms = t.get("files").and_then(Message::forms).unwrap();
    assert_eq!(
        forms.get(&locale::PluralCategory::One).map(String::as_str),
        Some("{count} file")
    );
    assert_eq!(
        forms
            .get(&locale::PluralCategory::Other)
            .map(String::as_str),
        Some("{count} files")
    );
}

#[test]
fn escaped_braces_are_literals() {
    let t = table(r#"{"greeting": "Use {{name}} and }} here"}"#).unwrap();
    assert_eq!(
        t.get("greeting").and_then(Message::as_text),
        Some("Use {{name}} and }} here")
    );
}

#[test]
fn several_files_merge_into_one_table() {
    let mut t = table(r#"{"a": "A"}"#).unwrap();
    t.merge_json("more.json", r#"{"b": "B"}"#).unwrap();
    assert_eq!(t.get("a").and_then(Message::as_text), Some("A"));
    assert_eq!(t.get("b").and_then(Message::as_text), Some("B"));
    assert_eq!(t.len(), 2);
}

#[test]
fn duplicate_keys_name_the_file_and_key() {
    let err = table(r#"{"same": "A", "same": "B"}"#).unwrap_err();
    let text = err.to_string();
    assert!(text.contains("en.json"), "{text}");
    assert!(text.contains("same"), "{text}");

    let mut t = table(r#"{"same": "A"}"#).unwrap();
    let err = t.merge_json("more.json", r#"{"same": "B"}"#).unwrap_err();
    let text = err.to_string();
    assert!(text.contains("more.json"), "{text}");
    assert!(text.contains("same"), "{text}");
}

#[test]
fn unknown_placeholders_are_rejected() {
    for json in [
        r#"{"bad": "Hi {0}"}"#,
        r#"{"bad": "Hi {user-id}"}"#,
        r#"{"bad": "Hi {name"}"#,
        r#"{"bad": "Hi name}"}"#,
    ] {
        let err = table(json).unwrap_err();
        let text = err.to_string();
        assert!(text.contains("en.json"), "{text}");
        assert!(text.contains("bad"), "{text}");
    }
}

#[test]
fn unknown_placeholders_in_plural_forms_name_the_key() {
    let err = table(r#"{"files": {"one": "{0}", "other": "{count}"}}"#).unwrap_err();
    let text = err.to_string();
    assert!(text.contains("en.json") && text.contains("files"), "{text}");
}

#[test]
fn missing_plural_categories_are_rejected() {
    let err = table(r#"{"files": {"other": "files"}}"#).unwrap_err();
    assert_eq!(
        err,
        TableError::MissingCategories {
            file: "en.json".into(),
            key: "files".into(),
            missing: vec![locale::PluralCategory::One],
        }
    );

    let ru = Locale::parse("ru").unwrap();
    let err = StringTable::from_json(
        ru,
        "ru.json",
        r#"{"files": {"one": "one", "few": "few", "many": "many"}}"#,
    )
    .unwrap_err();
    assert!(matches!(
        err,
        TableError::MissingCategories { ref missing, .. }
            if missing == &[locale::PluralCategory::Other]
    ));
}

#[test]
fn unknown_plural_categories_are_rejected() {
    let err = table(r#"{"files": {"lots": "many", "other": "other"}}"#).unwrap_err();
    assert_eq!(
        err,
        TableError::UnknownCategory {
            file: "en.json".into(),
            key: "files".into(),
            category: "lots".into(),
        }
    );
}

#[test]
fn a_table_can_reject_a_duplicate_plural_form() {
    let err = table(r#"{"files": {"one": "a", "one": "b", "other": "c"}}"#).unwrap_err();
    let text = err.to_string();
    assert!(text.contains("en.json") && text.contains("files"), "{text}");
}
