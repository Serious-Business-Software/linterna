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
}

/// A failed command. `valid` lists the choices the caller could have used (empty when none apply).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct AgentError {
    pub code: ErrorCode,
    pub message: String,
    pub valid: Vec<String>,
}

impl std::fmt::Display for AgentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)?;
        if !self.valid.is_empty() {
            write!(f, " (valid: {})", self.valid.join(", "))?;
        }
        Ok(())
    }
}

impl std::error::Error for AgentError {}
