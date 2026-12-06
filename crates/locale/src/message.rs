//! A message is either one text pattern or one plural form per CLDR category.

use crate::PluralCategory;
use std::collections::BTreeMap;

/// One localizable message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    /// A single pattern for every count.
    Text(String),
    /// One pattern per plural category.
    Plural(BTreeMap<PluralCategory, String>),
}

impl Message {
    /// The pattern of a text message.
    pub fn as_text(&self) -> Option<&str> {
        match self {
            Message::Text(text) => Some(text),
            Message::Plural(_) => None,
        }
    }

    /// The category patterns of a plural message.
    pub fn forms(&self) -> Option<&BTreeMap<PluralCategory, String>> {
        match self {
            Message::Text(_) => None,
            Message::Plural(forms) => Some(forms),
        }
    }
}

/// Returns every named argument in `text`, rejecting invalid or unbalanced braces.
///
/// ```
/// use locale::message::pattern_arguments;
///
/// assert_eq!(pattern_arguments("Hi {name}").unwrap(), ["name"]);
/// assert!(pattern_arguments("Hi {0}").is_err());
/// ```
pub fn pattern_arguments(text: &str) -> Result<Vec<String>, String> {
    let chars: Vec<char> = text.chars().collect();
    let mut names = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '{' if chars.get(i + 1) == Some(&'{') => i += 2,
            '{' => {
                i += 1;
                let start = i;
                while i < chars.len() && chars[i] != '}' {
                    i += 1;
                }
                if i == chars.len() {
                    return Err("unclosed placeholder".into());
                }
                let name: String = chars[start..i].iter().collect();
                if !valid_name(&name) {
                    return Err(format!("unknown placeholder {{{name}}}"));
                }
                names.push(name);
                i += 1;
            }
            '}' if chars.get(i + 1) == Some(&'}') => i += 2,
            '}' => return Err("unmatched closing brace".into()),
            _ => i += 1,
        }
    }
    Ok(names)
}

fn valid_name(name: &str) -> bool {
    let mut chars = name.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}
