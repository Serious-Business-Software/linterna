//! Replay queries (`docs/superpowers/specs/2026-12-19-replay-queries-contract.md`): the questions a `query` command
//! asks, their checks, and the shape of its answer.

use crate::{AgentError, ErrorCode};
use game::query::Condition;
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
    /// Spans where the value at a pointer stayed put for at least a duration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stuck: Option<Stuck>,
}

/// A `stuck` question (rule 12): give exactly one of `seconds` and `ticks`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Stuck {
    /// The JSON pointer whose value must stay put (`""` is refused; `/@input/...` reads the recorded inputs).
    pub pointer: String,
    /// The least time it stays put, 1 to 3600 seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seconds: Option<u32>,
    /// The least time it stays put, 1 to 10,000,000 ticks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ticks: Option<u32>,
    /// How far each integer in the value may move from where the span started (0, the default, means equal).
    #[serde(default)]
    pub within: u64,
    /// A condition such as `/alive == true` that must hold on every tick of a span.
    #[serde(rename = "while", default, skip_serializing_if = "Option::is_none")]
    pub while_: Option<String>,
}

/// How long a `stuck` value must stay put: seconds, turned into ticks with the game's tick rate, or ticks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Duration {
    Seconds(u32),
    Ticks(u32),
}

/// A condition and whether it reads the recorded inputs (its pointer then has `/@input` taken off).
#[derive(Clone, Debug, PartialEq)]
pub struct Cond {
    pub condition: Condition,
    pub on_input: bool,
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
    Stuck {
        pointer: String,
        least: Duration,
        within: u64,
        while_: Option<Cond>,
    },
}

impl Ask {
    /// The kind's name, as the answer's `kind` gives it.
    pub fn kind(&self) -> &'static str {
        match self {
            Ask::Changed(_) => "changed",
            Ask::Stuck { .. } => "stuck",
        }
    }

    /// Whether answering it reads the recorded inputs (rule 7).
    pub fn reads_input(&self) -> bool {
        match self {
            Ask::Changed(p) => on_input(p),
            Ask::Stuck {
                pointer, while_, ..
            } => on_input(pointer) || while_.as_ref().is_some_and(|c| c.on_input),
        }
    }

    /// Whether answering it reads the state every observed tick (rule 7).
    pub fn reads_state(&self) -> bool {
        match self {
            Ask::Changed(p) => !on_input(p),
            Ask::Stuck {
                pointer, while_, ..
            } => !on_input(pointer) || while_.as_ref().is_some_and(|c| !c.on_input),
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

/// Whether a pointer reads the recorded inputs: its first reference token is exactly `@input` (rule 7).
pub fn on_input(p: &str) -> bool {
    p == "/@input" || p.starts_with("/@input/")
}

/// Parses a condition, taking `/@input` off a pointer that reads the inputs.
fn condition(field: &str, text: &str) -> Result<Cond, AgentError> {
    let mut condition = Condition::parse(text).map_err(|e| bad(format!("{field}: {e}")))?;
    let on_input = on_input(&condition.pointer);
    if on_input {
        condition.pointer.drain(.."/@input".len());
    }
    Ok(Cond {
        condition,
        on_input,
    })
}

fn stuck(at: &str, s: Stuck) -> Result<Ask, AgentError> {
    let pointer = pointer(&format!("{at}.pointer"), &s.pointer)?;
    let least = match (s.seconds, s.ticks) {
        (Some(n @ 1..=3600), None) => Duration::Seconds(n),
        (None, Some(n @ 1..=10_000_000)) => Duration::Ticks(n),
        (Some(_), None) => return Err(bad(format!("{at}.seconds: must be 1 to 3600"))),
        (None, Some(_)) => return Err(bad(format!("{at}.ticks: must be 1 to 10000000"))),
        _ => return Err(bad(format!("{at}: give exactly one of seconds and ticks"))),
    };
    let while_ = match s.while_ {
        Some(text) => Some(condition(&format!("{at}.while"), &text)?),
        None => None,
    };
    Ok(Ask::Stuck {
        pointer,
        least,
        within: s.within,
        while_,
    })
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
        let ask = match (q.changed, q.stuck) {
            (Some(p), None) => Ask::Changed(pointer(&format!("{at}.changed"), &p)?),
            (None, Some(s)) => stuck(&format!("{at}.stuck"), s)?,
            _ => return Err(bad(format!("{at}: give exactly one of: changed, stuck"))),
        };
        asked.push(Asked { name, ask });
    }
    Ok(asked)
}
