//! `--set <json-pointer>=<json>` overrides applied to a game config before it is validated.

use crate::prelude::*;
use core::fmt;

#[derive(Debug, PartialEq, Eq)]
pub enum OverrideError {
    /// The item has no `=` between the pointer and the value.
    NoEquals { item: String },
    /// The pointer does not exist in the config (overrides change values, they never add fields).
    MissingPointer { pointer: String },
    /// The value after `=` is not JSON (strings need quotes: `/p2="bot"`).
    BadJson { pointer: String, reason: String },
}

impl fmt::Display for OverrideError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OverrideError::NoEquals { item } => {
                write!(
                    f,
                    "--set {item:?}: expected <json-pointer>=<json>, for example /p2=\"bot\""
                )
            }
            OverrideError::MissingPointer { pointer } => {
                write!(f, "--set {pointer}: no such field in the config")
            }
            OverrideError::BadJson { pointer, reason } => {
                write!(f, "--set {pointer}: the value is not valid JSON ({reason})")
            }
        }
    }
}

impl core::error::Error for OverrideError {}

/// Replaces the value at each pointer. The first bad item stops the run, leaving earlier ones applied.
pub fn apply_overrides(
    config: &mut serde_json::Value,
    sets: &[String],
) -> Result<(), OverrideError> {
    for item in sets {
        let Some((pointer, text)) = item.split_once('=') else {
            return Err(OverrideError::NoEquals { item: item.clone() });
        };
        let value: serde_json::Value =
            serde_json::from_str(text).map_err(|e| OverrideError::BadJson {
                pointer: pointer.to_string(),
                reason: e.to_string(),
            })?;
        let slot = match pointer {
            "" => None,
            p => config.pointer_mut(p),
        };
        *slot.ok_or_else(|| OverrideError::MissingPointer {
            pointer: pointer.to_string(),
        })? = value;
    }
    Ok(())
}

/// Like [`apply_overrides`] for A/B runs, with two more forms: `+<pointer>=<json>` adds a value (an object field, an
/// array item at an index, or `-` for the end of an array) and `-<pointer>` removes one. A plain `<pointer>=<json>` sets.
pub fn apply_patches(config: &mut serde_json::Value, ops: &[String]) -> Result<(), OverrideError> {
    use serde_json::Value;
    for op in ops {
        let (add, rest) = match op.as_bytes().first() {
            Some(b'+') => (true, &op[1..]),
            Some(b'-') => (false, &op[1..]),
            _ => {
                apply_overrides(config, core::slice::from_ref(op))?;
                continue;
            }
        };
        let (path, text) = if add {
            rest.split_once('=')
                .ok_or_else(|| OverrideError::NoEquals { item: op.clone() })?
        } else {
            (rest, "null")
        };
        let value: Value = serde_json::from_str(text).map_err(|e| OverrideError::BadJson {
            pointer: path.into(),
            reason: e.to_string(),
        })?;
        let missing = || OverrideError::MissingPointer {
            pointer: path.into(),
        };
        let (parent, key) = path.rsplit_once('/').ok_or_else(missing)?;
        let key = key.replace("~1", "/").replace("~0", "~");
        match config.pointer_mut(parent).ok_or_else(missing)? {
            Value::Array(items) => {
                let at = if add && key == "-" {
                    Some(items.len())
                } else {
                    key.parse::<usize>().ok()
                };
                match at {
                    Some(i) if add && i <= items.len() => items.insert(i, value),
                    Some(i) if !add && i < items.len() => drop(items.remove(i)),
                    _ => return Err(missing()),
                }
            }
            Value::Object(fields) if add => drop(fields.insert(key, value)),
            Value::Object(fields) if fields.contains_key(&key) => drop(fields.remove(&key)),
            _ => return Err(missing()),
        }
    }
    Ok(())
}
