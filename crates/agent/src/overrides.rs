//! `--set <json-pointer>=<json>` overrides applied to a game config before it is validated.

use std::fmt;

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

impl std::error::Error for OverrideError {}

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
