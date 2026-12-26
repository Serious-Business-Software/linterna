//! The difference between two game states as JSON, by RFC 6901 pointer (rewind-branch contract, rules 11 to 14).

use crate::prelude::*;
use alloc::collections::BTreeSet;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Changes kept per diff by default.
pub const MAX_DIFF_ENTRIES: usize = 64;

/// A side whose compact JSON is longer than this is replaced by `{"elided": true, "bytes": n}`.
pub const MAX_VALUE_BYTES: usize = 1024;

/// One value that differs. A side is `None` when the pointer is absent there.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Change {
    pub pointer: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    pub base: Option<Value>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    pub branch: Option<Value>,
}

/// A side that is present, `null` included, is `Some`; only a missing side is `None` (through `default`).
fn present<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Value>, D::Error> {
    Value::deserialize(d).map(Some)
}

/// The first changes in document order, how many there were in all, and whether any were dropped.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct StateDiff {
    pub changes: Vec<Change>,
    pub count: u32,
    pub truncated: bool,
}

struct Walk<'a> {
    ignore: BTreeSet<&'a str>,
    limit: usize,
    out: StateDiff,
}

/// The value, or a marker with its length when its compact JSON is longer than `MAX_VALUE_BYTES`.
fn elide(value: &Value) -> Value {
    let bytes = serde_json::to_string(value).map_or(0, |s| s.len());
    if bytes <= MAX_VALUE_BYTES {
        return value.clone();
    }
    serde_json::json!({"elided": true, "bytes": bytes})
}

/// True when `path` is `root` or lies under it, by whole segments.
fn under(path: &str, root: &str) -> bool {
    root.is_empty() || path == root || path.starts_with(root) && path[root.len()..].starts_with('/')
}

impl Walk<'_> {
    fn push(&mut self, pointer: &str, base: Option<&Value>, branch: Option<&Value>) {
        self.out.count = self.out.count.saturating_add(1);
        if self.out.changes.len() < self.limit {
            self.out.changes.push(Change {
                pointer: pointer.to_string(),
                base: base.map(elide),
                branch: branch.map(elide),
            });
        }
    }

    fn node(&mut self, path: &str, base: Option<&Value>, branch: Option<&Value>) {
        if self.ignore.contains(path) {
            return;
        }
        match (base, branch) {
            (Some(Value::Object(a)), Some(Value::Object(b))) => {
                let mut keys: Vec<&String> = a.keys().chain(b.keys()).collect();
                keys.sort_unstable();
                keys.dedup();
                for key in keys {
                    let escaped = key.replace('~', "~0").replace('/', "~1");
                    self.node(&format!("{path}/{escaped}"), a.get(key), b.get(key));
                }
            }
            (Some(Value::Array(a)), Some(Value::Array(b))) => {
                for i in 0..a.len().max(b.len()) {
                    self.node(&format!("{path}/{i}"), a.get(i), b.get(i));
                }
            }
            (a, b) if a != b => self.push(path, a, b),
            _ => {}
        }
    }
}

/// Compares `base` with `branch`: the whole values when `watch` is empty, otherwise the subtrees at those pointers in
/// order (a pointer with an ancestor in the list, or repeating an earlier one, adds nothing of its own), never anything
/// at or under an `ignore` pointer. A side longer than `MAX_VALUE_BYTES` as compact JSON is elided.
/// At most `limit` changes are kept; `count` counts them all. Pointers are not validated: a malformed one names nothing.
pub fn diff(
    base: &Value,
    branch: &Value,
    watch: &[String],
    ignore: &[String],
    limit: usize,
) -> StateDiff {
    let whole = [String::new()];
    let roots = if watch.is_empty() { &whole[..] } else { watch };
    let mut walk = Walk {
        ignore: ignore.iter().map(String::as_str).collect(),
        limit,
        out: StateDiff::default(),
    };
    for (i, root) in roots.iter().enumerate() {
        let covered = roots
            .iter()
            .enumerate()
            .any(|(j, p)| j != i && under(root, p) && (p != root || j < i));
        if covered || ignore.iter().any(|p| under(root, p)) {
            continue;
        }
        walk.node(root, base.pointer(root), branch.pointer(root));
    }
    walk.out.truncated = walk.out.count as usize > walk.out.changes.len();
    walk.out
}
