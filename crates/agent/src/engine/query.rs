//! The `query` command (replay-queries contract): one walk over a replay, every question watching each tick.

use super::{Engine, Progress, error, read_replay, walk::walk_replay};
use crate::query::{
    Ask, Asked, MATCH_BUDGET, MAX_MATCHES, MAX_STATE_TICKS, MAX_VALUE_BYTES, QueryResult, bad,
    check_questions,
};
use crate::{AgentError, ErrorCode, Response};
use serde_json::{Value, json};
use std::path::Path;

/// A question's matches as they come: every one counted, with its first and last tick, and the first ones listed
/// within the question's share of the budget (rule 18).
struct Matches {
    list: Vec<Value>,
    count: u64,
    bytes: usize,
    share: usize,
    truncated: bool,
    first: Option<u32>,
    last: Option<u32>,
}

impl Matches {
    fn new(share: usize) -> Matches {
        let (list, first, last) = (Vec::new(), None, None);
        Matches {
            list,
            count: 0,
            bytes: 0,
            share,
            truncated: false,
            first,
            last,
        }
    }

    /// Counts the match at `tick` and lists it unless the list is full; the first match that does not fit ends it.
    fn push(&mut self, tick: u32, m: Value) {
        self.count += 1;
        self.first.get_or_insert(tick);
        self.last = Some(tick);
        let n = size(&m);
        if !self.truncated && self.list.len() < MAX_MATCHES && self.bytes + n <= self.share {
            self.bytes += n;
            self.list.push(m);
        } else {
            self.truncated = true;
        }
    }
}

fn size(v: &Value) -> usize {
    serde_json::to_vec(v).map_or(0, |b| b.len())
}

/// A value for a match: itself, or `"too large (<n> bytes)"` when its compact JSON is over `MAX_VALUE_BYTES`.
fn capped(v: Value) -> Value {
    match size(&v) {
        n if n > MAX_VALUE_BYTES => Value::String(format!("too large ({n} bytes)")),
        _ => v,
    }
}

/// One question being answered: what it asks, what it has seen and what it found.
struct Watch {
    asked: Asked,
    /// `changed`: the value at the tick before, once one has been observed (`null` when missing).
    before: Option<Value>,
    found: Matches,
}

impl Watch {
    fn observe(&mut self, tick: u32, from: u32, state: Option<&Value>) {
        match &self.asked.ask {
            Ask::Changed(p) => {
                let now = state
                    .and_then(|s| s.pointer(p))
                    .cloned()
                    .unwrap_or(Value::Null);
                if let Some(before) = self.before.replace(now.clone())
                    && tick >= from
                    && before != now
                {
                    let (before, after) = (capped(before), capped(now));
                    self.found.push(
                        tick,
                        json!({"tick": tick, "before": before, "after": after}),
                    );
                }
            }
        }
    }

    /// The summary line (rule 19).
    fn summary(&self) -> String {
        let (name, n) = (&self.asked.name, self.found.count);
        let noun = match &self.asked.ask {
            Ask::Changed(_) if n == 1 => "change",
            Ask::Changed(_) => "changes",
        };
        match (self.found.first, self.found.last) {
            (Some(a), Some(b)) => format!("{name}: {n} {noun}, ticks {a}..{b}"),
            _ => format!("{name}: {n} {noun}"),
        }
    }
}

impl Engine {
    /// Answers `questions` about the replay at `path` over state ticks `from..=to` (rules 1 to 7, 18, 19).
    pub(super) fn query(
        &self,
        path: &Path,
        questions: &[Value],
        from: Option<u32>,
        to: Option<u32>,
        progress: &dyn Progress,
    ) -> Result<Response, AgentError> {
        let asked = check_questions(questions)?;
        let replay = read_replay(&self.resolve(path)?)?;
        let entry = self.replay_entry(&replay)?;
        let ticks = u32::try_from(replay.inputs.len()).unwrap_or(u32::MAX);
        let (from, to) = (from.unwrap_or(0), to.unwrap_or(ticks));
        if to > ticks {
            return Err(bad(format!(
                "to: tick {to} is past the end of the replay at tick {ticks}"
            )));
        }
        if from > to {
            return Err(bad(format!("from: tick {from} is after to, tick {to}")));
        }
        let reads_state = asked.iter().any(|a| a.ask.reads_state());
        if reads_state && to - from > MAX_STATE_TICKS {
            let message = format!(
                "a query that reads state observes at most {MAX_STATE_TICKS} ticks; from {from} to {to} is {}",
                to - from
            );
            return Err(error(ErrorCode::Limit, message));
        }
        let share = MATCH_BUDGET / asked.len();
        let mut watches: Vec<Watch> = (asked.into_iter())
            .map(|asked| Watch {
                asked,
                before: None,
                found: Matches::new(share),
            })
            .collect();
        let found = walk_replay(entry, &replay, progress, |s| {
            let tick = s.tick();
            if tick + 1 >= from {
                let state = if reads_state {
                    Some(s.state_json().map_err(|e| AgentError {
                        message: format!("the state at tick {tick} cannot be read: {}", e.message),
                        ..e
                    })?)
                } else {
                    None
                };
                for w in &mut watches {
                    w.observe(tick, from, state.as_ref());
                }
            }
            Ok(tick < to)
        })?;
        if let Some(d) = found {
            let message = format!(
                "the replay diverged at tick {} ({}) while queried, which verify reports as tick {}; nothing was \
                 answered",
                d.index + 1,
                d.what,
                d.index
            );
            return Err(error(ErrorCode::Replay, message));
        }
        let summary: Vec<String> = watches.iter().map(Watch::summary).collect();
        let results = (watches.into_iter())
            .map(|w| QueryResult {
                name: w.asked.name,
                kind: w.asked.ask.kind().to_string(),
                count: w.found.count,
                truncated: w.found.truncated,
                matches: w.found.list,
            })
            .collect();
        Ok(Response::Queried {
            game: replay.game.clone(),
            ticks,
            tick_rate: entry.tick_rate,
            from,
            to,
            results,
            summary: summary.join("\n"),
        })
    }
}
