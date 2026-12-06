//! String tables loaded from one JSON file per locale, with validation by file and key.

use crate::message::{Message, pattern_arguments};
use crate::{Locale, PluralCategory, plural_categories};
use serde::de::{self, MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

/// Why a string table could not be loaded or merged.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum TableError {
    /// The file was not a JSON object, or a value had the wrong shape.
    #[error("{file}: invalid JSON: {message}")]
    Json {
        /// The file that was being loaded.
        file: String,
        /// The parser's message, which names the duplicate key when there is one.
        message: String,
    },
    /// A key appeared twice, either in one file or across merged files.
    #[error("{file}: duplicate key {key:?}")]
    DuplicateKey {
        /// The file that was being loaded.
        file: String,
        /// The duplicated message key.
        key: String,
    },
    /// A plural form used a name that is not a CLDR category.
    #[error("{file}: key {key:?}: unknown plural category {category:?}")]
    UnknownCategory {
        /// The file that was being loaded.
        file: String,
        /// The message key.
        key: String,
        /// The rejected category name.
        category: String,
    },
    /// A plural message did not provide every category its locale can select.
    #[error("{file}: key {key:?}: missing plural categories {missing:?}")]
    MissingCategories {
        /// The file that was being loaded.
        file: String,
        /// The message key.
        key: String,
        /// The missing categories, in CLDR order.
        missing: Vec<PluralCategory>,
    },
    /// A pattern contained an invalid or unbalanced placeholder.
    #[error("{file}: key {key:?}: {problem}")]
    BadPlaceholder {
        /// The file that was being loaded.
        file: String,
        /// The message key.
        key: String,
        /// What was wrong with the pattern.
        problem: String,
    },
}

/// A locale's messages, keyed by a stable message key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StringTable {
    locale: Locale,
    messages: BTreeMap<String, Message>,
}

impl StringTable {
    /// Reads one JSON file for `locale`. `file` is the name used in every error.
    ///
    /// A value is either a text pattern or an object of plural forms:
    ///
    /// ```json
    /// {
    ///   "greeting": "Hello {name}",
    ///   "files": { "one": "{count} file", "other": "{count} files" }
    /// }
    /// ```
    pub fn from_json(locale: Locale, file: &str, json: &str) -> Result<StringTable, TableError> {
        let messages = parse_messages(&locale, file, json)?;
        Ok(StringTable { locale, messages })
    }

    /// Reads another file for this table's locale and adds its keys.
    ///
    /// A key already present in this table is a [`TableError::DuplicateKey`]. The table is left
    /// unchanged when any key in the new file is invalid.
    pub fn merge_json(&mut self, file: &str, json: &str) -> Result<(), TableError> {
        let messages = parse_messages(&self.locale, file, json)?;
        if let Some(key) = messages.keys().find(|key| self.messages.contains_key(*key)) {
            return Err(TableError::DuplicateKey {
                file: file.to_owned(),
                key: key.clone(),
            });
        }
        self.messages.extend(messages);
        Ok(())
    }

    /// The locale these messages are written in.
    pub fn locale(&self) -> &Locale {
        &self.locale
    }

    /// One message by key.
    pub fn get(&self, key: &str) -> Option<&Message> {
        self.messages.get(key)
    }

    /// How many keys the table holds.
    pub fn len(&self) -> usize {
        self.messages.len()
    }

    /// True when the table holds no keys.
    pub fn is_empty(&self) -> bool {
        self.messages.is_empty()
    }

    /// Every key and message in ascending key order.
    pub fn messages(&self) -> impl Iterator<Item = (&str, &Message)> {
        self.messages
            .iter()
            .map(|(key, message)| (key.as_str(), message))
    }
}

#[derive(Debug)]
struct RawTables {
    messages: BTreeMap<String, RawMessage>,
}

#[derive(Debug)]
enum RawMessage {
    Text(String),
    Plural(BTreeMap<String, String>),
}

impl<'de> Deserialize<'de> for RawTables {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct TablesVisitor;

        impl<'de> Visitor<'de> for TablesVisitor {
            type Value = RawTables;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an object of message keys")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut messages = BTreeMap::new();
                while let Some(key) = map.next_key::<String>()? {
                    let value = map
                        .next_value::<RawMessage>()
                        .map_err(|error| de::Error::custom(format!("key {key:?}: {error}")))?;
                    if messages.insert(key.clone(), value).is_some() {
                        return Err(de::Error::custom(format!("duplicate key {key:?}")));
                    }
                }
                Ok(RawTables { messages })
            }
        }

        deserializer.deserialize_map(TablesVisitor)
    }
}

impl<'de> Deserialize<'de> for RawMessage {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct MessageVisitor;

        impl<'de> Visitor<'de> for MessageVisitor {
            type Value = RawMessage;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a text pattern or an object of plural forms")
            }

            fn visit_str<E: de::Error>(self, text: &str) -> Result<Self::Value, E> {
                Ok(RawMessage::Text(text.to_owned()))
            }

            fn visit_string<E: de::Error>(self, text: String) -> Result<Self::Value, E> {
                Ok(RawMessage::Text(text))
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut forms = BTreeMap::new();
                while let Some(key) = map.next_key::<String>()? {
                    let value = map.next_value::<String>().map_err(|error| {
                        de::Error::custom(format!("plural form {key:?}: {error}"))
                    })?;
                    if forms.insert(key.clone(), value).is_some() {
                        return Err(de::Error::custom(format!("duplicate plural form {key:?}")));
                    }
                }
                Ok(RawMessage::Plural(forms))
            }
        }

        deserializer.deserialize_any(MessageVisitor)
    }
}

fn parse_messages(
    locale: &Locale,
    file: &str,
    json: &str,
) -> Result<BTreeMap<String, Message>, TableError> {
    let raw: RawTables = serde_json::from_str(json).map_err(|error| TableError::Json {
        file: file.to_owned(),
        message: error.to_string(),
    })?;
    let mut messages = BTreeMap::new();
    for (key, raw_message) in raw.messages {
        let message = match raw_message {
            RawMessage::Text(text) => {
                check_pattern(file, &key, &text)?;
                Message::Text(text)
            }
            RawMessage::Plural(forms) => {
                let mut parsed = BTreeMap::new();
                for (name, text) in forms {
                    let category = PluralCategory::from_str(&name).map_err(|_| {
                        TableError::UnknownCategory {
                            file: file.to_owned(),
                            key: key.clone(),
                            category: name.clone(),
                        }
                    })?;
                    check_pattern(file, &key, &text)?;
                    parsed.insert(category, text);
                }
                let missing: Vec<PluralCategory> = plural_categories(locale)
                    .iter()
                    .copied()
                    .filter(|category| !parsed.contains_key(category))
                    .collect();
                if !missing.is_empty() {
                    return Err(TableError::MissingCategories {
                        file: file.to_owned(),
                        key,
                        missing,
                    });
                }
                Message::Plural(parsed)
            }
        };
        messages.insert(key, message);
    }
    Ok(messages)
}

fn check_pattern(file: &str, key: &str, text: &str) -> Result<(), TableError> {
    pattern_arguments(text)
        .map(|_| ())
        .map_err(|problem| TableError::BadPlaceholder {
            file: file.to_owned(),
            key: key.to_owned(),
            problem,
        })
}
