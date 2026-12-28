//! Skill profiles as a goals file writes them: a preset's name, or fields starting from a preset (rules 6 and 7).

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

/// A skill profile: a preset's name, or fields (starting from `preset` when given).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum ProfileRef {
    Preset(String),
    Custom(ProfileSpec),
}

impl<'de> Deserialize<'de> for ProfileRef {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<ProfileRef, D::Error> {
        match Value::deserialize(d)? {
            Value::String(name) => Ok(ProfileRef::Preset(name)),
            other => ProfileSpec::deserialize(other)
                .map(ProfileRef::Custom)
                .map_err(serde::de::Error::custom),
        }
    }
}

/// A profile's fields. Without `preset`, every field is required (checked when resolving).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProfileSpec {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reaction_ms: Option<[u32; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hesitation_ms: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_hold_ms: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aim_error_deg: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub press_miss_per_mille: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hands: Option<Hands>,
}

/// Which inputs a player can reach (rule 6).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Hands {
    Both,
    /// Only the buttons in the `buttons` mask and, with `axis`, the axis, aim and crank are
    /// reachable; with `one_at_a_time`, a tick carries one of the axis, the buttons and a turning crank.
    One {
        buttons: u16,
        axis: bool,
        one_at_a_time: bool,
    },
}
