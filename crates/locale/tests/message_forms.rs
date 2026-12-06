//! A message is either one text pattern or one form per plural category.

use locale::{Locale, Message, PluralCategory};
use std::collections::BTreeMap;

#[test]
fn text_messages_expose_their_pattern_only() {
    let message = Message::Text("Hello {name}".into());
    assert_eq!(message.as_text(), Some("Hello {name}"));
    assert_eq!(message.forms(), None);
    let _ = Locale::parse("en").unwrap();
}

#[test]
fn plural_messages_expose_each_category() {
    let forms = BTreeMap::from([
        (PluralCategory::One, "{count} file".to_owned()),
        (PluralCategory::Other, "{count} files".to_owned()),
    ]);
    let message = Message::Plural(forms.clone());
    assert_eq!(message.as_text(), None);
    assert_eq!(message.forms(), Some(&forms));
}

#[test]
fn placeholder_names_are_validated() {
    assert_eq!(
        locale::message::pattern_arguments("Hello {name}, {{again}} {count}").unwrap(),
        ["name", "count"]
    );
    assert!(locale::message::pattern_arguments("Hello {0}").is_err());
    assert!(locale::message::pattern_arguments("Hello {name").is_err());
    assert!(locale::message::pattern_arguments("Hello name}").is_err());
}
