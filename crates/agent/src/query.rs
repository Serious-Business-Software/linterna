//! Replay queries (`docs/superpowers/specs/2026-12-19-replay-queries-contract.md`): the questions a `query` command
//! asks, their checks, and the shape of its answer.

use crate::{AgentError, ErrorCode};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The most questions one `query` asks (rule 1).
pub const MAX_QUESTIONS: usize = 32;
/// The most matches a result lists (rule 18).
pub const MAX_MATCHES: usize = 10_000;
/// The most compact JSON bytes all results' matches take together, shared equally by the questions (rule 18).
pub const MATCH_BUDGET: usize = 1 << 20;
/// The largest value a match carries; a larger one is replaced by `"too large (<n> bytes)"` (rule 18).
pub const MAX_VALUE_BYTES: usize = 4096;
/// The longest state range a query that reads state may observe (rule 3).
pub const MAX_STATE_TICKS: u32 = 1_000_000;

/// One question: an optional name and exactly one kind.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Question {
    /// 1 to 64 characters, unique in the call; `q<index>` when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Every tick whose value at this JSON pointer differs from the tick before (`""` is refused).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changed: Option<String>,
}

/// A checked question: its name and what it asks.
#[derive(Clone, Debug, PartialEq)]
pub struct Asked {
    pub name: String,
    pub ask: Ask,
}

/// What a checked question asks.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    Changed(String),
}

impl Ask {
    /// The kind's name, as the answer's `kind` gives it.
    pub fn kind(&self) -> &'static str {
        match self {
            Ask::Changed(_) => "changed",
        }
    }

    /// Whether answering it reads the state every observed tick (rule 7).
    pub fn reads_state(&self) -> bool {
        match self {
            Ask::Changed(_) => true,
        }
    }
}

/// One question's answer (rule 18).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct QueryResult {
    pub name: String,
    pub kind: String,
    /// How many matches there were, listed or not.
    pub count: u64,
    /// Whether some matches were left out of `matches`.
    pub truncated: bool,
    /// The first matches, in tick order.
    pub matches: Vec<Value>,
}

pub(crate) fn bad(message: String) -> AgentError {
    AgentError {
        code: ErrorCode::BadInputs,
        message,
        valid: Vec::new(),
    }
}

/// Checks an RFC 6901 pointer as `state` takes it; `""`, the whole state, is refused here (rule 7).
fn pointer(field: &str, p: &str) -> Result<String, AgentError> {
    if !p.starts_with('/') {
        return Err(bad(format!(
            "{field}: {p:?} must start with '/' (the whole state \"\" is refused)"
        )));
    }
    let mut chars = p.chars();
    while let Some(c) = chars.next() {
        if c == '~' && !matches!(chars.next(), Some('0' | '1')) {
            return Err(bad(format!(
                "{field}: in {p:?}, '~' must be followed by '0' or '1'"
            )));
        }
    }
    Ok(p.to_string())
}

/// Checks the questions of a `query` (rules 1, 3, 11): their count, each one's shape, kind and fields, and their
/// names. Every error is `bad_inputs` naming the field by path.
pub fn check_questions(questions: &[Value]) -> Result<Vec<Asked>, AgentError> {
    if questions.is_empty() || questions.len() > MAX_QUESTIONS {
        let n = questions.len();
        return Err(bad(format!(
            "questions: {n} given; there must be 1 to {MAX_QUESTIONS}"
        )));
    }
    let mut asked: Vec<Asked> = Vec::new();
    for (i, raw) in questions.iter().enumerate() {
        let at = format!("questions[{i}]");
        let q = Question::deserialize(raw).map_err(|e| bad(format!("{at}: {e}")))?;
        let name = match q.name {
            Some(n) if n.is_empty() || n.chars().count() > 64 => {
                return Err(bad(format!("{at}.name: must be 1 to 64 characters")));
            }
            Some(n) => n,
            None => format!("q{i}"),
        };
        if asked.iter().any(|a| a.name == name) {
            return Err(bad(format!("{at}.name: {name:?} is already used")));
        }
        let ask = match q.changed {
            Some(p) => Ask::Changed(pointer(&format!("{at}.changed"), &p)?),
            None => return Err(bad(format!("{at}: give exactly one of: changed"))),
        };
        asked.push(Asked { name, ask });
    }
    Ok(asked)
}
