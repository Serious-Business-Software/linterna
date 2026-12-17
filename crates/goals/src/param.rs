//! Parameters the tuner may change: config values on integer grids (rule 3).

use serde::{Deserialize, Serialize};

/// A config value the tuner may change: a grid from `min` to `max` in steps of `step` (rule 3).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ParamSpec {
    pub pointer: String,
    pub kind: ParamKind,
    /// How an `Fx` parameter is written in the game's config; required for `fx`, refused for `int`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encoding: Option<Encoding>,
    pub min: String,
    pub max: String,
    pub step: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ParamKind {
    Int,
    Fx,
}

/// `raw`: the `Fx` raw `i32` (as `serde_fx`); `decimal`: a decimal string such as `"1.25"`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Encoding {
    Raw,
    Decimal,
}
