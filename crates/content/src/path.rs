//! Logical paths: the names of files inside a pack, independent of any filesystem (contract rule 2).

use crate::ContentError;
use crate::prelude::*;

/// Bytes in a whole path, at most.
pub const MAX_PATH_BYTES: usize = 200;
/// Bytes in one component, at most.
pub const MAX_COMPONENT_BYTES: usize = 64;
/// Components in a path, at most.
pub const MAX_COMPONENTS: usize = 16;

/// A validated logical path such as `levels/cave.json`: 1 to 16 lowercase ASCII components joined by `/`. Ordered by
/// its bytes, which is the order `.lpak` files and the pack hash use.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LogicalPath(String);

impl LogicalPath {
    /// `text` if it follows every path rule, otherwise an error naming the first rule it breaks.
    pub fn new(text: &str) -> Result<LogicalPath, ContentError> {
        check(text).map_err(|problem| ContentError::Path {
            path: text.to_string(),
            problem,
        })?;
        Ok(LogicalPath(text.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The text after the last `.` of the last component, if it has one (`png` for `art/hero.png`).
    pub fn extension(&self) -> Option<&str> {
        let name = self.0.rsplit('/').next().unwrap_or(&self.0);
        name.rsplit_once('.').map(|(_, ext)| ext)
    }

    /// Whether this path lies under the directory `prefix` (`""` holds every path; `"levels"` holds `levels/a.json`
    /// but not `levels.json`).
    pub fn is_under(&self, prefix: &str) -> bool {
        let prefix = prefix.trim_end_matches('/');
        prefix.is_empty()
            || self
                .0
                .strip_prefix(prefix)
                .is_some_and(|rest| rest.starts_with('/'))
    }
}

impl core::fmt::Display for LogicalPath {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(&self.0)
    }
}

fn check(text: &str) -> Result<(), String> {
    if text.is_empty() {
        return Err("a path cannot be empty".into());
    }
    if text.len() > MAX_PATH_BYTES {
        return Err(format!("longer than {MAX_PATH_BYTES} bytes"));
    }
    if text == "pack.json" {
        return Err("pack.json is the manifest, not a file of the pack".into());
    }
    let components: Vec<&str> = text.split('/').collect();
    if components.len() > MAX_COMPONENTS {
        return Err(format!("more than {MAX_COMPONENTS} components"));
    }
    components.iter().try_for_each(|c| component(c))
}

fn component(c: &str) -> Result<(), String> {
    if c.is_empty() {
        return Err("an empty component (a leading, trailing or doubled `/`)".into());
    }
    if c == "." || c == ".." {
        return Err(format!("`{c}` is not allowed as a component"));
    }
    if c.starts_with('.') {
        return Err(format!("`{c}` starts with `.`"));
    }
    if c.ends_with('.') {
        return Err(format!("`{c}` ends with `.`"));
    }
    if c.len() > MAX_COMPONENT_BYTES {
        return Err(format!(
            "component `{c}` is longer than {MAX_COMPONENT_BYTES} bytes"
        ));
    }
    if let Some(bad) = c.chars().find(|ch| !allowed(*ch)) {
        return Err(if bad.is_ascii_uppercase() {
            format!("`{c}` has an uppercase letter; use lowercase")
        } else {
            format!("`{c}` has the character {bad:?}; use a-z, 0-9, `_`, `-` and `.`")
        });
    }
    let stem = c.split('.').next().unwrap_or(c);
    if reserved(stem) {
        return Err(format!("`{c}` is a reserved device name on Windows"));
    }
    Ok(())
}

fn allowed(ch: char) -> bool {
    ch.is_ascii_lowercase() || ch.is_ascii_digit() || matches!(ch, '_' | '-' | '.')
}

fn reserved(stem: &str) -> bool {
    match stem {
        "con" | "prn" | "aux" | "nul" => true,
        _ => {
            let digit = stem.as_bytes().last().copied().unwrap_or(0);
            stem.len() == 4 && matches!(&stem[..3], "com" | "lpt") && (b'1'..=b'9').contains(&digit)
        }
    }
}
