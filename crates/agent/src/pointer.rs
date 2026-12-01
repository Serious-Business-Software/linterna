//! JSON-pointer lookup (RFC 6901) whose misses name the deepest valid prefix and the choices there.

use crate::{AgentError, ErrorCode};
use serde_json::Value;

/// The value at `pointer` (`""` is the whole value). A miss is `BadPointer`, naming the deepest valid prefix, with
/// `valid` set to that prefix's keys (an object), `["0..len"]` (an array) or nothing (a scalar).
pub fn lookup<'a>(value: &'a Value, pointer: &str) -> Result<&'a Value, AgentError> {
    if pointer.is_empty() {
        return Ok(value);
    }
    let Some(rest) = pointer.strip_prefix('/') else {
        let message = format!("pointer {pointer:?} must be empty or start with '/'");
        return Err(miss(value, message));
    };
    let mut here = value;
    let mut prefix = String::new();
    for raw in rest.split('/') {
        let token = raw.replace("~1", "/").replace("~0", "~");
        let next = match here {
            Value::Object(map) => map.get(&token),
            Value::Array(items) => index(&token).and_then(|i| items.get(i)),
            _ => None,
        };
        let Some(next) = next else {
            let message = format!(
                "pointer {pointer:?}: no {token:?} under {prefix:?}, the deepest valid prefix"
            );
            return Err(miss(here, message));
        };
        here = next;
        prefix.push('/');
        prefix.push_str(raw);
    }
    Ok(here)
}

/// An array index: decimal digits with no leading zero (RFC 6901), so `"01"` and `"-"` never match.
fn index(token: &str) -> Option<usize> {
    let digits = !token.is_empty() && token.bytes().all(|b| b.is_ascii_digit());
    if !digits || token.len() > 1 && token.starts_with('0') {
        return None;
    }
    token.parse().ok()
}

fn miss(here: &Value, message: String) -> AgentError {
    let valid = match here {
        Value::Object(map) => map.keys().cloned().collect(),
        Value::Array(items) => vec![format!("0..{}", items.len())],
        _ => Vec::new(),
    };
    AgentError {
        code: ErrorCode::BadPointer,
        message,
        valid,
    }
}
