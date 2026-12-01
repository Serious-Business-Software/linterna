//! `--set <json-pointer>=<json>` overrides, shared with the agent interface (the logic lives in `agent::overrides`).

pub use agent::overrides::{OverrideError, apply_overrides};
