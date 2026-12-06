//! Messages interpolate named arguments, localize integers, escape braces and select plurals.

use locale::{Args, FormatError, Locale, Message, PluralCategory, StringTable};

fn locale(tag: &str) -> Locale {
    Locale::parse(tag).unwrap()
}

fn table(tag: &str, file: &str, json: &str) -> StringTable {
    StringTable::from_json(locale(tag), file, json).unwrap()
}

#[test]
fn named_arguments_and_numbers_interpolate() {
    let t = table("en", "en.json", r#"{"files": "{name} has {count} files"}"#);
    let args = Args::new().with("name", "Ada").with("count", 1_234_i64);
    assert_eq!(
        t.get("files")
            .unwrap()
            .format(&locale("en"), &args)
            .unwrap(),
        "Ada has 1,234 files"
    );

    let de = locale("de");
    let args = Args::new().with("name", "Ada").with("count", 1_234_i64);
    assert_eq!(
        t.get("files").unwrap().format(&de, &args).unwrap(),
        "Ada has 1.234 files"
    );
}

#[test]
fn escaped_braces_are_literal_and_do_not_interpolate() {
    let t = table(
        "en",
        "en.json",
        r#"{"braces": "{{name}} is literal, {name} is not"}"#,
    );
    let args = Args::new().with("name", "Ada");
    assert_eq!(
        t.get("braces")
            .unwrap()
            .format(&locale("en"), &args)
            .unwrap(),
        "{name} is literal, Ada is not"
    );

    let t = table("en", "en.json", r#"{"close": "a }} b"}"#);
    assert_eq!(
        t.get("close")
            .unwrap()
            .format(&locale("en"), &Args::new())
            .unwrap(),
        "a } b"
    );
}

#[test]
fn a_missing_argument_names_itself() {
    let t = table("en", "en.json", r#"{"hello": "Hello {name}"}"#);
    let err = t
        .get("hello")
        .unwrap()
        .format(&locale("en"), &Args::new())
        .unwrap_err();
    assert_eq!(
        err,
        FormatError::MissingArgument {
            name: "name".into()
        }
    );
}

#[test]
fn english_plural_selects_one_or_other() {
    let t = table(
        "en",
        "en.json",
        r#"{"files": {"one": "{count} file", "other": "{count} files"}}"#,
    );
    let message = t.get("files").unwrap();
    for (count, expected) in [
        (0, "0 files"),
        (1, "1 file"),
        (2, "2 files"),
        (21, "21 files"),
    ] {
        let args = Args::new().with("count", count);
        assert_eq!(
            message.format(&locale("en"), &args).unwrap(),
            expected,
            "count {count}"
        );
    }
}

#[test]
fn russian_plural_uses_all_three_integer_forms() {
    let t = table(
        "ru",
        "ru.json",
        r#"{"files": {
            "one": "{count} файл",
            "few": "{count} файла",
            "many": "{count} файлов",
            "other": "{count} файла"
        }}"#,
    );
    let message = t.get("files").unwrap();
    for (count, expected) in [
        (1, "1 файл"),
        (2, "2 файла"),
        (5, "5 файлов"),
        (11, "11 файлов"),
        (21, "21 файл"),
        (22, "22 файла"),
        (25, "25 файлов"),
        (111, "111 файлов"),
    ] {
        let args = Args::new().with("count", count);
        assert_eq!(
            message.format(&locale("ru"), &args).unwrap(),
            expected,
            "count {count}"
        );
    }
}

#[test]
fn arabic_plural_uses_zero_one_two_few_many_and_other() {
    let t = table(
        "ar",
        "ar.json",
        r#"{"files": {
            "zero": "zero",
            "one": "one",
            "two": "two",
            "few": "few",
            "many": "many",
            "other": "other"
        }}"#,
    );
    let message = t.get("files").unwrap();
    for (count, expected) in [
        (0, "zero"),
        (1, "one"),
        (2, "two"),
        (3, "few"),
        (11, "many"),
        (100, "other"),
        (101, "other"),
    ] {
        let args = Args::new().with("count", count);
        assert_eq!(
            message.format(&locale("ar"), &args).unwrap(),
            expected,
            "count {count}"
        );
    }
}

#[test]
fn french_zero_is_singular() {
    let t = table(
        "fr",
        "fr.json",
        r#"{"files": {"one": "{count} fichier", "many": "{count} de fichiers", "other": "{count} fichiers"}}"#,
    );
    let message = t.get("files").unwrap();
    for (count, expected) in [(0, "0 fichier"), (1, "1 fichier"), (2, "2 fichiers")] {
        let args = Args::new().with("count", count);
        assert_eq!(
            message.format(&locale("fr"), &args).unwrap(),
            expected,
            "count {count}"
        );
    }
}

#[test]
fn a_plural_needs_an_integer_count() {
    let message = Message::Plural(
        [
            (PluralCategory::One, "{count} file".to_owned()),
            (PluralCategory::Other, "{count} files".to_owned()),
        ]
        .into_iter()
        .collect(),
    );
    let err = message
        .format(&locale("en"), &Args::new().with("count", "many"))
        .unwrap_err();
    assert_eq!(
        err,
        FormatError::CountNotInteger {
            name: "count".into()
        }
    );
}

#[test]
fn a_plural_form_can_use_other_arguments() {
    let t = table(
        "en",
        "en.json",
        r#"{"files": {"one": "{name} has {count} file", "other": "{name} has {count} files"}}"#,
    );
    let args = Args::new().with("name", "Ada").with("count", 2);
    assert_eq!(
        t.get("files")
            .unwrap()
            .format(&locale("en"), &args)
            .unwrap(),
        "Ada has 2 files"
    );
}
