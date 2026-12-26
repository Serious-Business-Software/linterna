//! `pack.json`, pack format 1 (contract rule 5).

use crate::prelude::*;
use crate::{ContentError, Limits, LogicalPath};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The pack format this engine reads and writes.
pub const PACK_FORMAT: u32 = 1;

/// A pack's manifest. Unknown fields are refused; the optional lists may be omitted.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PackManifest {
    /// The pack format, 1.
    pub format: u32,
    /// 1 to 64 of `a-z`, `0-9`, `_` and `-`, starting with a letter or digit.
    pub id: String,
    /// `MAJOR.MINOR.PATCH`, each 0 to 65535 without leading zeros.
    pub version: String,
    /// The `Game::NAME` of the game it is for.
    pub game: String,
    /// 1 to 80 characters, shown to players.
    pub title: String,
    /// Up to 2000 characters.
    #[serde(default)]
    pub description: String,
    /// Up to 16 names, each 1 to 80 characters.
    #[serde(default)]
    pub authors: Vec<String>,
    /// Free text shown to players.
    #[serde(default)]
    pub license: String,
    /// Ids of packs that must load earlier in the content set.
    #[serde(default)]
    pub requires: Vec<String>,
    /// The WebAssembly mods this pack carries.
    #[serde(default)]
    pub mods: Vec<ModEntry>,
}

/// One mod of a pack.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModEntry {
    /// The same rule as a pack id; unique in the pack.
    pub name: String,
    /// A file of this pack ending in `.wasm`.
    #[schemars(with = "String")]
    pub module: LogicalPath,
    /// The game's mod API version it was written for.
    pub api: u32,
}

impl Serialize for LogicalPath {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for LogicalPath {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<LogicalPath, D::Error> {
        let text = String::deserialize(d)?;
        LogicalPath::new(&text).map_err(serde::de::Error::custom)
    }
}

impl PackManifest {
    /// Parses and checks `pack.json` text (rule 5). `name` labels errors before the id is known (a file name).
    pub fn parse(bytes: &[u8], name: &str, limits: &Limits) -> Result<PackManifest, ContentError> {
        let bad = |problem: String| ContentError::Manifest {
            pack: name.to_string(),
            problem,
        };
        if bytes.len() as u64 > u64::from(limits.manifest_bytes) {
            return Err(ContentError::TooLarge {
                what: format!("pack {name}: pack.json"),
                limit: u64::from(limits.manifest_bytes),
            });
        }
        let value: serde_json::Value =
            serde_json::from_slice(bytes).map_err(|e| bad(e.to_string()))?;
        if let Some(format) = value.get("format").and_then(|f| f.as_u64())
            && format > u64::from(PACK_FORMAT)
        {
            return Err(bad(format!(
                "made for a newer Linterna (pack format {format}, this one reads {PACK_FORMAT})"
            )));
        }
        let manifest: PackManifest =
            serde_json::from_value(value).map_err(|e| bad(e.to_string()))?;
        manifest
            .check(limits)
            .map_err(|problem| ContentError::Manifest {
                pack: if valid_id(&manifest.id) {
                    manifest.id.clone()
                } else {
                    name.to_string()
                },
                problem,
            })?;
        Ok(manifest)
    }

    fn check(&self, limits: &Limits) -> Result<(), String> {
        if self.format != PACK_FORMAT {
            return Err(format!("format must be {PACK_FORMAT}"));
        }
        if !valid_id(&self.id) {
            return Err(format!("id {:?}: {ID_RULE}", self.id));
        }
        if !valid_version(&self.version) {
            return Err(format!(
                "version {:?} must be MAJOR.MINOR.PATCH, each 0 to 65535 without leading zeros",
                self.version
            ));
        }
        if self.game.is_empty() || self.game.len() > 64 {
            return Err("game must be 1 to 64 characters".into());
        }
        text_len("title", &self.title, 1, 80)?;
        text_len("description", &self.description, 0, 2000)?;
        text_len("license", &self.license, 0, 200)?;
        if self.authors.len() > 16 {
            return Err("at most 16 authors".into());
        }
        for a in &self.authors {
            text_len("each author", a, 1, 80)?;
        }
        if self.requires.len() > 64 {
            return Err("at most 64 required packs".into());
        }
        for r in &self.requires {
            if !valid_id(r) {
                return Err(format!("requires {r:?}: {ID_RULE}"));
            }
            if *r == self.id {
                return Err("a pack cannot require itself".into());
            }
        }
        if self.mods.len() > limits.mods as usize {
            return Err(format!("more than {} mods", limits.mods));
        }
        for (i, m) in self.mods.iter().enumerate() {
            if !valid_id(&m.name) {
                return Err(format!("mod name {:?}: {ID_RULE}", m.name));
            }
            if self.mods[..i].iter().any(|o| o.name == m.name) {
                return Err(format!("two mods are named {:?}", m.name));
            }
            if m.module.extension() != Some("wasm") {
                return Err(format!(
                    "mod {}: module {} must end in .wasm",
                    m.name, m.module
                ));
            }
        }
        Ok(())
    }
}

const ID_RULE: &str = "use 1 to 64 of a-z, 0-9, `_` and `-`, starting with a letter or digit";

/// Whether `id` is a valid pack id or mod name.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
        && id.bytes().next().is_some_and(|b| b.is_ascii_alphanumeric())
}

fn valid_version(v: &str) -> bool {
    let parts: Vec<&str> = v.split('.').collect();
    parts.len() == 3
        && parts.iter().all(|p| {
            !p.is_empty()
                && p.len() <= 5
                && p.bytes().all(|b| b.is_ascii_digit())
                && (p.len() == 1 || !p.starts_with('0'))
                && p.parse::<u32>().is_ok_and(|n| n <= 65_535)
        })
}

fn text_len(field: &str, text: &str, min: usize, max: usize) -> Result<(), String> {
    let n = text.chars().count();
    if n < min || n > max {
        return Err(format!("{field} must be {min} to {max} characters"));
    }
    if text.chars().any(|c| c.is_control() && c != '\n') {
        return Err(format!("{field} has a control character"));
    }
    Ok(())
}

/// The JSON schema of `pack.json`, format 1, for agents and tools.
pub fn pack_schema() -> serde_json::Value {
    serde_json::to_value(schemars::schema_for!(PackManifest)).unwrap_or_default()
}
