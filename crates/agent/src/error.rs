//! The error every agent command returns: a code, a message and the valid choices.

use schemars::JsonSchema;
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    UnknownGame,
    UnknownSession,
    BadPointer,
    BadConfig,
    BadInputs,
    Limit,
    Replay,
    Capture,
    Io,
    Cancelled,
    Path,
    NoWindow,
}

/// A failed command. `valid` lists the choices the caller could have used (empty when none apply).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema, thiserror::Error)]
#[error("{message}{}", valid_suffix(.valid))]
pub struct AgentError {
    pub code: ErrorCode,
    pub message: String,
    pub valid: Vec<String>,
}

fn valid_suffix(valid: &[String]) -> String {
    if valid.is_empty() {
        String::new()
    } else {
        format!(" (valid: {})", valid.join(", "))
    }
}
