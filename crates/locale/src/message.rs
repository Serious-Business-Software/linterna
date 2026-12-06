//! Messages interpolate named arguments and plural forms into localized text.

use crate::number::format_integer;
use crate::{Locale, PluralCategory, plural_category};
use std::collections::BTreeMap;

/// One localizable message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    /// A single pattern for every count.
    Text(String),
    /// One pattern per plural category.
    Plural(BTreeMap<PluralCategory, String>),
}

/// A value supplied to a message placeholder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Arg {
    /// Text inserted as written.
    Text(String),
    /// An integer inserted with the locale's grouping separator.
    Integer(i64),
}

impl From<&str> for Arg {
    fn from(value: &str) -> Self {
        Arg::Text(value.to_owned())
    }
}

impl From<String> for Arg {
    fn from(value: String) -> Self {
        Arg::Text(value)
    }
}

impl From<i32> for Arg {
    fn from(value: i32) -> Self {
        Arg::Integer(i64::from(value))
    }
}

impl From<i64> for Arg {
    fn from(value: i64) -> Self {
        Arg::Integer(value)
    }
}

/// Named arguments for one message.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Args {
    values: BTreeMap<String, Arg>,
}

impl Args {
    /// An empty argument set.
    pub fn new() -> Args {
        Args {
            values: BTreeMap::new(),
        }
    }

    /// Inserts or replaces one argument.
    pub fn insert(&mut self, name: impl Into<String>, value: impl Into<Arg>) {
        self.values.insert(name.into(), value.into());
    }

    /// Inserts one argument and returns the set for chaining.
    ///
    /// ```
    /// use locale::Args;
    ///
    /// let args = Args::new().with("name", "Ada").with("count", 2);
    /// assert_eq!(args.get("name"), Some(&locale::Arg::Text("Ada".into())));
    /// ```
    pub fn with(mut self, name: impl Into<String>, value: impl Into<Arg>) -> Args {
        self.insert(name, value);
        self
    }

    /// One argument by name.
    pub fn get(&self, name: &str) -> Option<&Arg> {
        self.values.get(name)
    }

    /// How many arguments the set holds.
    pub fn len(&self) -> usize {
        self.values.len()
    }

    /// True when the set is empty.
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }
}

/// Why a message could not be rendered.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum FormatError {
    /// A placeholder had no matching argument.
    #[error("missing argument {name:?}")]
    MissingArgument {
        /// The missing argument name.
        name: String,
    },
    /// A plural message's `count` argument was not an integer.
    #[error("argument {name:?} must be an integer")]
    CountNotInteger {
        /// The argument name, always `count`.
        name: String,
    },
    /// A plural message had no pattern for the selected category.
    #[error("plural category {category} has no form")]
    MissingPluralForm {
        /// The category that was selected.
        category: PluralCategory,
    },
    /// A manually built message contained an invalid pattern.
    #[error("invalid message pattern: {problem}")]
    BadPattern {
        /// What was wrong with the pattern.
        problem: String,
    },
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

    /// Renders the message with `locale`'s plural rules and number grouping.
    ///
    /// ```
    /// use locale::{Args, Locale, Message};
    ///
    /// let message = Message::Text("Hello {name}".into());
    /// let args = Args::new().with("name", "Ada");
    /// assert_eq!(
    ///     message.format(&Locale::parse("en").unwrap(), &args).unwrap(),
    ///     "Hello Ada"
    /// );
    /// ```
    pub fn format(&self, locale: &Locale, args: &Args) -> Result<String, FormatError> {
        match self {
            Message::Text(text) => render_pattern(text, locale, args),
            Message::Plural(forms) => {
                let count = match args.get("count") {
                    Some(Arg::Integer(count)) => *count,
                    Some(Arg::Text(_)) => {
                        return Err(FormatError::CountNotInteger {
                            name: "count".into(),
                        });
                    }
                    None => {
                        return Err(FormatError::MissingArgument {
                            name: "count".into(),
                        });
                    }
                };
                let category = plural_category(locale, count);
                let pattern = forms
                    .get(&category)
                    .or_else(|| forms.get(&PluralCategory::Other))
                    .ok_or(FormatError::MissingPluralForm { category })?;
                render_pattern(pattern, locale, args)
            }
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
    let mut names = Vec::new();
    for piece in parse_pattern(text)? {
        if let Piece::Argument(name) = piece {
            names.push(name);
        }
    }
    Ok(names)
}

enum Piece {
    Text(String),
    Argument(String),
}

fn parse_pattern(text: &str) -> Result<Vec<Piece>, String> {
    let chars: Vec<char> = text.chars().collect();
    let mut pieces = Vec::new();
    let mut literal = String::new();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '{' if chars.get(i + 1) == Some(&'{') => {
                literal.push('{');
                i += 2;
            }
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
                if !literal.is_empty() {
                    pieces.push(Piece::Text(std::mem::take(&mut literal)));
                }
                pieces.push(Piece::Argument(name));
                i += 1;
            }
            '}' if chars.get(i + 1) == Some(&'}') => {
                literal.push('}');
                i += 2;
            }
            '}' => return Err("unmatched closing brace".into()),
            c => {
                literal.push(c);
                i += 1;
            }
        }
    }
    if !literal.is_empty() {
        pieces.push(Piece::Text(literal));
    }
    Ok(pieces)
}

fn render_pattern(text: &str, locale: &Locale, args: &Args) -> Result<String, FormatError> {
    let mut out = String::new();
    for piece in parse_pattern(text).map_err(|problem| FormatError::BadPattern { problem })? {
        match piece {
            Piece::Text(text) => out.push_str(&text),
            Piece::Argument(name) => match args.get(&name) {
                Some(Arg::Text(value)) => out.push_str(value),
                Some(Arg::Integer(value)) => out.push_str(&format_integer(locale, *value)),
                None => return Err(FormatError::MissingArgument { name }),
            },
        }
    }
    Ok(out)
}

fn valid_name(name: &str) -> bool {
    let mut chars = name.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}
