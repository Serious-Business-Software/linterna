//! Replay queries that re-run a recorded `GameReplay` and inspect its JSON state over time.

use crate::Game;
use crate::prelude::*;
use crate::replay::GameReplay;
use crate::session::{Session, SessionError};
use content::ContentLibrary;
use core::fmt;
use core::ops::{ControlFlow, RangeInclusive};
use fixed::StateHash;
use serde_json::Value;

/// Comparison operator used by a [`Condition`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

impl fmt::Display for Op {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Op::Eq => "==",
            Op::Ne => "!=",
            Op::Lt => "<",
            Op::Le => "<=",
            Op::Gt => ">",
            Op::Ge => ">=",
        })
    }
}

/// One comparison on a game's JSON state at an RFC 6901 JSON pointer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Condition {
    pub pointer: String,
    pub op: Op,
    pub value: Value,
}

/// Why parsing or evaluating a replay query failed.
#[derive(thiserror::Error, Debug)]
pub enum QueryError {
    #[error(transparent)]
    Session(#[from] SessionError),
    #[error("invalid condition: {0}")]
    InvalidCondition(String),
    #[error("{}", format_order_err(pointer, *op, actual.as_ref(), expected))]
    NonIntegerOrder {
        pointer: String,
        op: Op,
        actual: Option<Value>,
        expected: Value,
    },
    #[error("step failed at tick {tick}: {reason}")]
    StepFailed { tick: u32, reason: String },
}

fn format_order_err(ptr: &str, op: Op, actual: Option<&Value>, expected: &Value) -> String {
    match actual {
        Some(a) => format!(
            "ordered comparison {op} at {ptr:?} requires integers on both sides (state is {a}, condition is {expected})"
        ),
        None => format!(
            "ordered comparison {op} at {ptr:?} requires an integer condition value (got {expected})"
        ),
    }
}

fn invalid(msg: impl Into<String>) -> QueryError {
    QueryError::InvalidCondition(msg.into())
}

fn step_failed(tick: u32, reason: impl Into<String>) -> QueryError {
    QueryError::StepFailed {
        tick,
        reason: reason.into(),
    }
}

fn is_op_char(c: char) -> bool {
    matches!(c, '=' | '!' | '<' | '>')
}

fn as_integer(v: &Value) -> Option<i128> {
    v.as_i64()
        .map(i128::from)
        .or_else(|| v.as_u64().map(i128::from))
}

impl Condition {
    /// Parses text of the form `<pointer> <op> <json>`, such as `/score/0 >= 3`. The empty RFC 6901 root pointer `""` and pointers containing whitespace are not parsed from text and can be constructed directly in [`Condition`].
    pub fn parse(text: &str) -> Result<Condition, QueryError> {
        let s = text.trim();
        if s.is_empty() {
            return Err(invalid("condition is empty"));
        }
        if s.starts_with(is_op_char) {
            return Err(invalid("missing JSON pointer before operator"));
        }
        let ws = s.find(char::is_whitespace);
        let ws_try = ws.map(|i| parse_split(&s[..i], s[i..].trim_start()));
        if let Some(Ok(cond)) = ws_try {
            return Ok(cond);
        }
        let compact_try = s
            .find(is_op_char)
            .filter(|&i| ws.is_none_or(|w| i < w))
            .map(|i| parse_split(&s[..i], &s[i..]));
        if let Some(Ok(cond)) = compact_try {
            return Ok(cond);
        }
        if let (Some(i), Some(Err(ws_err))) = (ws, ws_try) {
            if !s[i..].trim_start().starts_with(is_op_char)
                && let Some(Err(compact_err)) = compact_try
                && (s[..i].ends_with(is_op_char)
                    || !matches!(&compact_err, QueryError::InvalidCondition(m) if m.starts_with("unknown operator")))
            {
                return Err(compact_err);
            }
            return Err(ws_err);
        }
        match compact_try {
            Some(Err(err)) => Err(err),
            _ => {
                validate_pointer(s, false)?;
                Err(invalid("missing comparison operator"))
            }
        }
    }

    fn non_integer_err(&self, actual: Option<Value>) -> QueryError {
        QueryError::NonIntegerOrder {
            pointer: self.pointer.clone(),
            op: self.op,
            actual,
            expected: self.value.clone(),
        }
    }

    /// Checks the condition before evaluation: a valid pointer, and an integer value for an ordered comparison.
    /// [`Condition::eval`] assumes this passed.
    pub fn check(&self) -> Result<(), QueryError> {
        validate_pointer(&self.pointer, true)?;
        if matches!(self.op, Op::Lt | Op::Le | Op::Gt | Op::Ge) && as_integer(&self.value).is_none()
        {
            return Err(self.non_integer_err(None));
        }
        Ok(())
    }

    /// Whether the condition holds on `state`, a game's JSON state. A missing pointer does not hold; an ordered
    /// comparison on a value that is not an integer is an error.
    pub fn holds(&self, state: &Value) -> Result<bool, QueryError> {
        self.check()?;
        self.eval(state)
    }

    /// Whether the condition holds on `state`, without [`Condition::check`]: a missing pointer does not hold, and an
    /// ordered comparison on a state value that is not an integer is an error.
    pub fn eval(&self, state: &Value) -> Result<bool, QueryError> {
        let Some(actual) = state.pointer(&self.pointer) else {
            return Ok(false);
        };
        match self.op {
            Op::Eq => Ok(actual == &self.value),
            Op::Ne => Ok(actual != &self.value),
            Op::Lt | Op::Le | Op::Gt | Op::Ge => {
                let (Some(lhs), Some(rhs)) = (as_integer(actual), as_integer(&self.value)) else {
                    return Err(self.non_integer_err(Some(actual.clone())));
                };
                Ok(match self.op {
                    Op::Lt => lhs < rhs,
                    Op::Le => lhs <= rhs,
                    Op::Gt => lhs > rhs,
                    Op::Ge => lhs >= rhs,
                    Op::Eq | Op::Ne => unreachable!(),
                })
            }
        }
    }
}

fn parse_split(pointer: &str, rest: &str) -> Result<Condition, QueryError> {
    validate_pointer(pointer, false)?;
    let op_end = if rest.starts_with(is_op_char) {
        rest.find(|c: char| !is_op_char(c)).unwrap_or(rest.len())
    } else {
        rest.find(char::is_whitespace).unwrap_or(rest.len())
    };
    let op = match &rest[..op_end] {
        "==" => Op::Eq,
        "!=" => Op::Ne,
        "<" => Op::Lt,
        "<=" => Op::Le,
        ">" => Op::Gt,
        ">=" => Op::Ge,
        other => {
            return Err(invalid(format!(
                "unknown operator {other:?}, expected one of ==, !=, <, <=, >, >="
            )));
        }
    };
    let val_str = rest[op_end..].trim();
    if val_str.is_empty() {
        return Err(invalid("missing JSON value after operator"));
    }
    let value: Value = serde_json::from_str(val_str)
        .map_err(|e| invalid(format!("invalid JSON value {val_str:?}: {e}")))?;
    Ok(Condition {
        pointer: pointer.to_string(),
        op,
        value,
    })
}

fn validate_pointer(pointer: &str, allow_empty: bool) -> Result<(), QueryError> {
    if pointer.is_empty() {
        return if allow_empty {
            Ok(())
        } else {
            Err(invalid("missing JSON pointer before operator"))
        };
    }
    if !pointer.starts_with('/') {
        return Err(invalid(format!(
            "JSON pointer {pointer:?} must start with '/'"
        )));
    }
    let mut chars = pointer.chars();
    while let Some(c) = chars.next() {
        if c == '~' && !matches!(chars.next(), Some('0' | '1')) {
            return Err(invalid(format!(
                "invalid escape in JSON pointer {pointer:?}: '~' must be followed by '0' or '1'"
            )));
        }
    }
    Ok(())
}

fn eval_tick<G: Game>(s: &Session<G>, tick: u32, cond: &Condition) -> Result<bool, QueryError> {
    let state = s
        .state_json()
        .map_err(|e| step_failed(tick, e.to_string()))?;
    cond.eval(&state)
}

fn eval_replay<G: Game>(
    replay: &GameReplay,
    cond: &Condition,
    library: Option<&ContentLibrary>,
    mut on_tick: impl FnMut(u32, bool) -> ControlFlow<()>,
) -> Result<(), QueryError> {
    cond.check()?;
    let mut session = match library {
        Some(library) => Session::<G>::from_replay_in(replay, library, u32::MAX)?,
        None => Session::<G>::from_replay(replay, u32::MAX)?,
    };
    if !replay.hashes.is_empty() && replay.hashes.len() != replay.inputs.len() {
        return Err(step_failed(
            0,
            "replay inputs and hashes have different lengths",
        ));
    }
    if on_tick(0, eval_tick(&session, 0, cond)?).is_break() {
        return Ok(());
    }
    for (idx, input) in replay.inputs.iter().enumerate() {
        let tick = u32::try_from(idx + 1)
            .map_err(|_| step_failed(u32::MAX, "replay exceeds maximum tick count"))?;
        let hash = session.step(input);
        if let Some(hex) = replay.hashes.get(idx) {
            let expected = StateHash::from_hex(hex)
                .ok_or_else(|| step_failed(tick, format!("hashes[{idx}] is not 16 hex digits")))?;
            if hash != expected {
                return Err(step_failed(
                    tick,
                    format!(
                        "state hash mismatch: expected {}, got {}",
                        expected.to_hex(),
                        hash.to_hex()
                    ),
                ));
            }
        }
        if on_tick(tick, eval_tick(&session, tick, cond)?).is_break() {
            return Ok(());
        }
    }
    Ok(())
}

/// Returns the first tick from 0 through the replay's last tick where `cond` holds, or `None` if it never holds. Stops stepping as soon as a matching tick is found.
pub fn first_tick<G: Game>(
    replay: &GameReplay,
    cond: &Condition,
) -> Result<Option<u32>, QueryError> {
    first_tick_with::<G>(replay, cond, None)
}

/// [`first_tick`] for a replay with content, whose packs are resolved in `library`.
pub fn first_tick_in<G: Game>(
    replay: &GameReplay,
    cond: &Condition,
    library: &ContentLibrary,
) -> Result<Option<u32>, QueryError> {
    first_tick_with::<G>(replay, cond, Some(library))
}

fn first_tick_with<G: Game>(
    replay: &GameReplay,
    cond: &Condition,
    library: Option<&ContentLibrary>,
) -> Result<Option<u32>, QueryError> {
    let mut found = None;
    eval_replay::<G>(replay, cond, library, |tick, matched| {
        if matched {
            found = Some(tick);
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    })?;
    Ok(found)
}

/// Returns every inclusive run of consecutive ticks from 0 through the replay's last tick where `cond` holds.
pub fn spans<G: Game>(
    replay: &GameReplay,
    cond: &Condition,
) -> Result<Vec<RangeInclusive<u32>>, QueryError> {
    spans_with::<G>(replay, cond, None)
}

/// [`spans`] for a replay with content, whose packs are resolved in `library`.
pub fn spans_in<G: Game>(
    replay: &GameReplay,
    cond: &Condition,
    library: &ContentLibrary,
) -> Result<Vec<RangeInclusive<u32>>, QueryError> {
    spans_with::<G>(replay, cond, Some(library))
}

fn spans_with<G: Game>(
    replay: &GameReplay,
    cond: &Condition,
    library: Option<&ContentLibrary>,
) -> Result<Vec<RangeInclusive<u32>>, QueryError> {
    let mut runs = Vec::new();
    let mut start: Option<u32> = None;
    let mut last: u32 = 0;
    eval_replay::<G>(replay, cond, library, |tick, matched| {
        if matched {
            if start.is_none() {
                start = Some(tick);
            }
            last = tick;
        } else if let Some(run_start) = start.take() {
            runs.push(run_start..=last);
        }
        ControlFlow::Continue(())
    })?;
    if let Some(run_start) = start {
        runs.push(run_start..=last);
    }
    Ok(runs)
}

/// Returns how many ticks from 0 through the replay's last tick satisfy `cond`.
pub fn count<G: Game>(replay: &GameReplay, cond: &Condition) -> Result<u32, QueryError> {
    count_with::<G>(replay, cond, None)
}

/// [`count`] for a replay with content, whose packs are resolved in `library`.
pub fn count_in<G: Game>(
    replay: &GameReplay,
    cond: &Condition,
    library: &ContentLibrary,
) -> Result<u32, QueryError> {
    count_with::<G>(replay, cond, Some(library))
}

fn count_with<G: Game>(
    replay: &GameReplay,
    cond: &Condition,
    library: Option<&ContentLibrary>,
) -> Result<u32, QueryError> {
    let mut total: u64 = 0;
    eval_replay::<G>(replay, cond, library, |_, matched| {
        if matched {
            total += 1;
        }
        ControlFlow::Continue(())
    })?;
    u32::try_from(total).map_err(|_| step_failed(u32::MAX, "matched tick count exceeds u32::MAX"))
}
