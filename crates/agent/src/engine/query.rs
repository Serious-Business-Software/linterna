//! The `query` command (replay-queries contract): one walk over a replay, every question watching each tick.

use super::{Engine, Progress, error, read_replay, walk::walk_replay_probed};
use crate::query::{
    Ask, Asked, Cond, Duration, MATCH_BUDGET, MAX_MATCHES, MAX_STATE_TICKS, MAX_VALUE_BYTES,
    QueryResult, bad, check_questions, on_input,
};
use crate::{AgentError, ErrorCode, Response};
use game::probe::{ProbeLog, ProbeMatches};
use game::replay::EventRecord;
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

    /// Counts `n` matches at `tick` that were not listed.
    fn skip(&mut self, tick: u32, n: u64) {
        if n > 0 {
            self.count += n;
            self.first.get_or_insert(tick);
            self.last = Some(tick);
            self.truncated = true;
        }
    }

    /// Whether another match could still be listed.
    fn listing(&self) -> bool {
        !self.truncated && self.list.len() < MAX_MATCHES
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

/// What the questions see at a tick: the state (when any question reads it) and the recorded inputs that led there
/// (when any question reads them; none at tick 0).
struct Seen<'a> {
    tick: u32,
    state: Option<&'a Value>,
    input: Option<&'a Value>,
    /// The events of the step that led here (none at tick 0).
    events: &'a [EventRecord],
    /// What each probe filter saw during the step that led here, by filter index.
    probes: &'a [ProbeMatches],
}

impl Seen<'_> {
    /// The value at `p` in the state, or in the inputs for an `/@input` pointer (rule 7).
    fn at(&self, p: &str) -> Option<&Value> {
        match on_input(p) {
            true => self.input?.pointer(&p["/@input".len()..]),
            false => self.state?.pointer(p),
        }
    }

    /// Whether `c` holds here; a missing value does not hold (rule 17 for the error).
    fn holds(&self, c: &Cond, name: &str) -> Result<bool, AgentError> {
        let Some(target) = (if c.on_input { self.input } else { self.state }) else {
            return Ok(false);
        };
        let tick = self.tick;
        (c.condition.eval(target))
            .map_err(|e| bad(format!("question {name:?} at tick {tick}: {e}")))
    }
}

/// Whether `b` is near `a`: equal, or with `within` the same shape with every integer at most `within` apart (rule 12).
fn near(a: &Value, b: &Value, within: u64) -> bool {
    if within == 0 {
        return a == b;
    }
    let int = |v: &Value| {
        v.as_i64()
            .map(i128::from)
            .or_else(|| v.as_u64().map(i128::from))
    };
    match (a, b) {
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(p, q)| near(p, q, within))
        }
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len()
                && x.iter()
                    .all(|(k, p)| y.get(k).is_some_and(|q| near(p, q, within)))
        }
        _ => match (int(a), int(b)) {
            (Some(p), Some(q)) => (p - q).unsigned_abs() <= u128::from(within),
            _ => a == b,
        },
    }
}

/// A `stuck` question's open span (its anchor tick and value, and the last tick near it), its least length in ticks
/// and the longest span reported as (ticks, from, to).
#[derive(Default)]
struct Spans {
    open: Option<(u32, Value, u32)>,
    least: u32,
    longest: Option<(u32, u32, u32)>,
}

impl Spans {
    /// Ends the open span, reporting it when it is longer than `least` ticks, with its anchor value for `stuck`.
    fn close(&mut self, found: &mut Matches, stuck: bool) {
        let Some((from, value, to)) = self.open.take() else {
            return;
        };
        let ticks = to - from + 1;
        if ticks > self.least {
            if self.longest.is_none_or(|(n, ..)| ticks > n) {
                self.longest = Some((ticks, from, to));
            }
            let mut m = json!({"from": from, "to": to, "ticks": ticks});
            if stuck {
                m["value"] = capped(value);
            }
            found.push(from, m);
        }
    }
}

/// One question being answered: what it asks, what it has seen and what it found.
struct Watch {
    asked: Asked,
    /// `changed`: the value at the tick before, once one has been observed (`null` when missing).
    before: Option<Value>,
    spans: Spans,
    found: Matches,
    /// `probes`: its filter in the walk's probe log, and the probes it dropped.
    filter: Option<usize>,
    dropped: u64,
}

impl Watch {
    fn observe(&mut self, seen: &Seen, from: u32) -> Result<(), AgentError> {
        let tick = seen.tick;
        match &self.asked.ask {
            Ask::Changed(p) => {
                let now = seen.at(p).cloned().unwrap_or(Value::Null);
                if let Some(before) = self.before.replace(now.clone())
                    && tick >= from
                    && before != now
                {
                    let (before, after) = (capped(before), capped(now));
                    let m = json!({"tick": tick, "before": before, "after": after});
                    self.found.push(tick, m);
                }
            }
            Ask::Stuck { .. } if tick < from => {}
            Ask::Stuck {
                pointer,
                within,
                while_,
                ..
            } => {
                let ok = match while_ {
                    Some(c) => seen.holds(c, &self.asked.name)?,
                    None => true,
                };
                let now = if ok { seen.at(pointer) } else { None };
                let open = self.spans.open.as_ref();
                match now {
                    Some(v) if open.is_some_and(|(_, a, _)| near(a, v, *within)) => {
                        if let Some(span) = self.spans.open.as_mut() {
                            span.2 = tick;
                        }
                    }
                    Some(v) => {
                        self.spans.close(&mut self.found, true);
                        self.spans.open = Some((tick, v.clone(), tick));
                    }
                    None => self.spans.close(&mut self.found, true),
                }
            }
            _ if tick < from => {}
            Ask::When(c, _) => match seen.holds(c, &self.asked.name)? {
                true if self.spans.open.is_some() => {
                    if let Some(span) = self.spans.open.as_mut() {
                        span.2 = tick;
                    }
                }
                true => self.spans.open = Some((tick, Value::Null, tick)),
                false => self.spans.close(&mut self.found, false),
            },
            Ask::Events(q) => {
                for e in seen.events {
                    let id = q.id.is_none_or(|id| id == e.id);
                    if e.kind == q.kind && id && q.value.is_none_or(|v| v == e.value) {
                        let m = json!({"tick": tick, "kind": e.kind, "id": e.id, "value": e.value});
                        self.found.push(tick, m);
                    }
                }
            }
            Ask::Values(q) if q.at.binary_search(&tick).is_ok() => {
                let values: serde_json::Map<String, Value> = (q.pointers.iter())
                    .map(|p| {
                        let v = match p.is_empty() {
                            true => seen.state.cloned(),
                            false => seen.at(p).cloned(),
                        };
                        (p.clone(), capped(v.unwrap_or(Value::Null)))
                    })
                    .collect();
                self.found
                    .push(tick, json!({"tick": tick, "values": values}));
            }
            Ask::Values(_) => {}
            Ask::Probes(_) => {
                let Some(seen) = self.filter.and_then(|i| seen.probes.get(i)) else {
                    return Ok(());
                };
                self.dropped += seen.dropped;
                for p in &seen.probes {
                    let value = capped(p.value.clone());
                    let m = json!({"tick": tick, "kind": p.kind, "id": p.id, "value": value});
                    self.found.push(tick, m);
                }
                self.found.skip(tick, seen.unlisted);
            }
        }
        Ok(())
    }

    /// The summary line (rule 19).
    fn summary(&self, rate: u32) -> String {
        let (name, n) = (&self.asked.name, self.found.count);
        let noun = match (&self.asked.ask, n) {
            (Ask::Changed(_), 1) => "change",
            (Ask::Changed(_), _) => "changes",
            (Ask::Stuck { .. } | Ask::When(..), 1) => "span",
            (Ask::Stuck { .. } | Ask::When(..), _) => "spans",
            (Ask::Events(_), 1) => "event",
            (Ask::Events(_), _) => "events",
            (Ask::Values(_), 1) => "tick",
            (Ask::Values(_), _) => "ticks",
            (Ask::Probes(_), 1) => "probe",
            (Ask::Probes(_), _) => "probes",
        };
        if let Some((ticks, a, b)) = self.spans.longest {
            let tenths = (u64::from(ticks) * 10 + u64::from(rate / 2)) / u64::from(rate.max(1));
            let secs = format!("{}.{}", tenths / 10, tenths % 10);
            return format!("{name}: {n} {noun}, longest {ticks} ticks ({secs} s) at {a}..{b}");
        }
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
        let reads_input = asked.iter().any(|a| a.ask.reads_input());
        if reads_state && to - from > MAX_STATE_TICKS {
            let message = format!(
                "a query that reads state observes at most {MAX_STATE_TICKS} ticks; from {from} to {to} is {}",
                to - from
            );
            return Err(error(ErrorCode::Limit, message));
        }
        for (i, a) in asked.iter().enumerate() {
            if let Ask::Values(v) = &a.ask
                && let Some(t) = v.at.iter().find(|t| !(from..=to).contains(*t))
            {
                let at = format!("questions[{i}].values.at");
                return Err(bad(format!(
                    "{at}: tick {t} is outside from..=to, {from}..={to}"
                )));
            }
        }
        let share = MATCH_BUDGET / asked.len();
        let mut log = ProbeLog::new();
        let mut watches: Vec<Watch> = (asked.into_iter())
            .map(|asked| {
                let least = match &asked.ask {
                    Ask::Stuck { least, .. } => match *least {
                        Duration::Seconds(n) => n.saturating_mul(entry.tick_rate),
                        Duration::Ticks(n) => n,
                    },
                    Ask::When(_, n) => n - 1,
                    _ => 0,
                };
                let spans = Spans {
                    least,
                    ..Spans::default()
                };
                let found = Matches::new(share);
                let filter = match &asked.ask {
                    Ask::Probes(p) => log.add(p.kind.as_deref(), p.id),
                    _ => None,
                };
                Watch {
                    asked,
                    before: None,
                    spans,
                    found,
                    filter,
                    dropped: 0,
                }
            })
            .collect();
        let found = walk_replay_probed(entry, &replay, progress, &mut log, |s, log| {
            let tick = s.tick();
            let probes = log.take();
            if tick + 1 >= from {
                let state = if reads_state {
                    Some(s.state_json().map_err(|e| AgentError {
                        message: format!("the state at tick {tick} cannot be read: {}", e.message),
                        ..e
                    })?)
                } else {
                    None
                };
                let input = match tick {
                    t if t > 0 && reads_input => {
                        serde_json::to_value(replay.inputs[t as usize - 1]).ok()
                    }
                    _ => None,
                };
                let (state, input) = (state.as_ref(), input.as_ref());
                let events = match tick {
                    t if t > 0 => &replay.events[t as usize - 1][..],
                    _ => &[],
                };
                let seen = Seen {
                    tick,
                    state,
                    input,
                    events,
                    probes: if tick >= from { &probes } else { &[] },
                };
                for w in &mut watches {
                    w.observe(&seen, from)?;
                }
            }
            for w in &watches {
                if let Some(i) = w.filter {
                    log.set_listing(i, tick + 1 >= from && w.found.listing());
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
        for w in &mut watches {
            let stuck = matches!(w.asked.ask, Ask::Stuck { .. });
            w.spans.close(&mut w.found, stuck);
        }
        let rate = entry.tick_rate;
        let summary: Vec<String> = watches.iter().map(|w| w.summary(rate)).collect();
        let results = (watches.into_iter())
            .map(|w| QueryResult {
                name: w.asked.name,
                kind: w.asked.ask.kind().to_string(),
                count: w.found.count,
                truncated: w.found.truncated,
                matches: w.found.list,
                dropped: w.filter.map(|_| w.dropped),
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
