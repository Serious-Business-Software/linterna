//! Writing edited values into a config file's text and changing nothing else in it (contract rules 10 and 11).

use crate::Edit;
use core::ops::Range;
use serde::Serialize;
use serde::de::{DeserializeOwned, IgnoredAny};
use serde_json::ser::{PrettyFormatter, Serializer};
use serde_json::{Deserializer, Value};

/// Why a file's text cannot take an edit. All but `NotJson` hold the edit's pointer.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SpliceError {
    #[error("the file is not JSON: {0}")]
    NotJson(String),
    #[error("{0:?} is not a JSON pointer")]
    NotAPointer(String),
    #[error("{0:?} is an array item the file does not have")]
    MissingItem(String),
    #[error("{0:?} is inside a value of the file that is not an object or array")]
    NotAParent(String),
    #[error("{0:?} is not in the completed config")]
    Incomplete(String),
}

/// Writes each edit's `new` into `text`. Only the edited values' own text is replaced. A key the text lacks is added last
/// in its nearest parent that is there, with whole missing parents taken from `completed`, the running config.
///
/// Of equal keys in one object the last counts, as it does to `serde_json`.
pub fn splice(text: &str, edits: &[Edit], completed: &Value) -> Result<String, SpliceError> {
    serde_json::from_str::<Value>(text).map_err(|e| SpliceError::NotJson(e.to_string()))?;
    let mut text = text.to_string();
    for edit in edits {
        let (at, new) = place(&text, edit, completed)?;
        text.replace_range(at, &new);
    }
    Ok(text)
}

/// The bytes of `text`, which is JSON, that one edit replaces, and what with.
fn place(
    text: &str,
    edit: &Edit,
    completed: &Value,
) -> Result<(Range<usize>, String), SpliceError> {
    let path = &edit.path;
    if !path.is_empty() && !path.starts_with('/') {
        return Err(SpliceError::NotAPointer(path.clone()));
    }
    let mut value = value_at(text, 0);
    for (slash, _) in path.match_indices('/') {
        let rest = &path[slash + 1..];
        let end = path.len() - rest.find('/').map_or(0, |next| rest.len() - next);
        let key = path[slash + 1..end].replace("~1", "/").replace("~0", "~");
        let object = match text.as_bytes()[value.start] {
            b'{' => true,
            b'[' => false,
            _ => return Err(SpliceError::NotAParent(path.clone())),
        };
        let items = items(text, value.start);
        let found = match object {
            true => items.iter().rfind(|item| item.key == key),
            false => index(&key).and_then(|i| items.get(i)),
        };
        value = match found {
            Some(item) => item.value.clone(),
            None if object => {
                let new = missing(edit, end, completed);
                let new = new.ok_or_else(|| SpliceError::Incomplete(path.clone()))?;
                return Ok(insert(text, value, items.last(), items.len(), &key, &new));
            }
            None => return Err(SpliceError::MissingItem(path.clone())),
        };
    }
    Ok((value, edit.new.to_string()))
}

/// The value to add at the first `end` bytes of the edit's pointer: the edit's own, or the whole parent holding it.
fn missing(edit: &Edit, end: usize, completed: &Value) -> Option<Value> {
    let (parent, rest) = edit.path.split_at(end);
    if rest.is_empty() {
        return Some(edit.new.clone());
    }
    let mut whole = completed.pointer(parent)?.clone();
    *whole.pointer_mut(rest)? = edit.new.clone();
    Some(whole)
}

/// An array index as `Value::pointer` reads it: no sign and no leading zero.
fn index(key: &str) -> Option<usize> {
    let plain = !key.starts_with('+') && (key == "0" || !key.starts_with('0'));
    plain.then(|| key.parse().ok())?
}

/// One item of an array, whose key is empty, or one member of an object.
struct Item {
    /// Where the item's text starts: at its key, or at its value in an array.
    start: usize,
    key: String,
    key_end: usize,
    value: Range<usize>,
}

/// The items of the object or array that opens at `open`.
fn items(text: &str, open: usize) -> Vec<Item> {
    let object = text.as_bytes()[open] == b'{';
    let mut items = Vec::new();
    let mut at = skip_space(text, open + 1);
    while !matches!(text.as_bytes()[at], b'}' | b']') {
        let (start, mut key, mut key_end) = (at, String::new(), at);
        if object {
            (key, key_end) = read(text, at);
            // Past the colon.
            at = skip_space(text, key_end) + 1;
        }
        let value = value_at(text, at);
        at = skip_space(text, value.end);
        if text.as_bytes()[at] == b',' {
            at = skip_space(text, at + 1);
        }
        items.push(Item {
            start,
            key,
            key_end,
            value,
        });
    }
    items
}

fn value_at(text: &str, at: usize) -> Range<usize> {
    let start = skip_space(text, at);
    start..read::<IgnoredAny>(text, start).1
}

/// Reads the JSON value at `at` and gives where it ends.
fn read<T: DeserializeOwned>(text: &str, at: usize) -> (T, usize) {
    let mut values = Deserializer::from_str(&text[at..]).into_iter();
    let value = values.next().and_then(Result::ok);
    let value = value.expect("the whole text was parsed before");
    (value, at + values.byte_offset())
}

fn skip_space(text: &str, at: usize) -> usize {
    text.len() - text[at..].trim_start_matches(is_space).len()
}

fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\r' | '\n')
}

/// Adds a member after `last`, the last of `count` in `object`, laid out as `last` is. In an empty object it goes on a
/// line of its own if the file has more than one.
fn insert(
    text: &str,
    object: Range<usize>,
    last: Option<&Item>,
    count: usize,
    key: &str,
    value: &Value,
) -> (Range<usize>, String) {
    let line = text[..object.start].rfind('\n').map_or(0, |n| n + 1);
    let outer = indent(&text[line..]);
    let key = Value::from(key);
    let Some(last) = last else {
        let at = object.start + 1..object.start + 1;
        let whole_file = text[..object.start].trim_matches(is_space).is_empty();
        if !whole_file && !text.trim_matches(is_space).contains('\n') {
            return (at, format!("{key}: {value}"));
        }
        let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
        let mut indents = text.lines().filter(|line| !line.trim().is_empty());
        let unit = indents.find_map(|line| Some(indent(line)).filter(|i| !i.is_empty()));
        let unit = unit.unwrap_or("  ");
        let start = format!("{eol}{outer}{unit}");
        let value = pretty(value, unit, &start);
        // A closing brace on its own line stays there.
        let own_line = text[at.start..object.end - 1].contains('\n');
        let end = if own_line {
            ""
        } else {
            &format!("{eol}{outer}")
        };
        return (at, format!("{start}{key}: {value}{end}"));
    };
    let at = last.value.end..last.value.end;
    let before = text[..last.start].trim_end_matches(is_space).len();
    let gap = &text[before..last.start];
    let colon = &text[last.key_end..last.value.start];
    let colon = if colon.contains('\n') { ": " } else { colon };
    let Some(newline) = gap.rfind('\n') else {
        // One sibling on the brace's line says nothing about the space after a comma, but its colon does.
        let gap = match count {
            1 if colon.ends_with(' ') => " ",
            1 => "",
            _ => gap,
        };
        return (at, format!(",{gap}{key}{colon}{value}"));
    };
    let start = &gap[newline - usize::from(gap[..newline].ends_with('\r'))..];
    let unit = gap[newline + 1..].strip_prefix(outer).unwrap_or("");
    let unit = if unit.is_empty() { "  " } else { unit };
    let value = pretty(value, unit, start);
    (at, format!(",{start}{key}{colon}{value}"))
}

/// The spaces and tabs a line starts with.
fn indent(line: &str) -> &str {
    &line[..line.len() - line.trim_start_matches([' ', '\t']).len()]
}

/// JSON over several lines, each after the first starting with `start`, a line break and an indent.
fn pretty(value: &Value, unit: &str, start: &str) -> String {
    let mut out = Vec::new();
    let format = PrettyFormatter::with_indent(unit.as_bytes());
    let written = value.serialize(&mut Serializer::with_formatter(&mut out, format));
    written.expect("a JSON value can be written");
    // The only line breaks in it are the formatter's: those in strings are escaped.
    let text = String::from_utf8(out).expect("JSON is UTF-8");
    text.replace('\n', start)
}
