//! Rewind, change, branch: re-run a replay beside a changed copy of it and report where the two futures part
//! (`docs/superpowers/specs/2026-12-19-rewind-branch-contract.md`).

use crate::engine::{open_replay, run_ticks, supported};
use crate::overrides::apply_overrides;
use crate::{AgentError, DynSession, ErrorCode, GameEntry, MAX_STEP_TICKS, Progress};
use crate::{StepInputs, UiRejected};
use fixed::StateHash;
use game::replay::{EventRecord, GameReplay};
use game::state_diff::{MAX_DIFF_ENTRIES, StateDiff, diff};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The most ticks `diff_at` may name, and the most pointers `watch` and `ignore` may each hold.
pub const MAX_DIFF_TICKS: usize = 16;

/// What to change and what to report (contract rules 2 to 9): config overrides present from tick 0, replacement
/// inputs for ticks `at .. at + n` (`ticks` is required for held inputs and must match a list's length), the last
/// tick compared (the replay's length when `None`) and the ticks to diff.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BranchSpec {
    pub sets: Vec<String>,
    pub at: u32,
    pub inputs: Option<StepInputs>,
    pub ticks: Option<u32>,
    pub until: Option<u32>,
    pub diff_at: Vec<u32>,
    /// State mode (rule 8a): compare only these subtrees, never the ignored ones, and with `ignore_initial` never
    /// what already differs at tick 0 (rule 8b).
    pub watch: Vec<String>,
    pub ignore: Vec<String>,
    pub ignore_initial: bool,
}

/// A tick where two runs differ, and in what: `hash`, `events` or `state`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Divergence {
    pub tick: u32,
    pub what: String,
}

/// The diff of both runs' states at one tick.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TickDiff {
    pub tick: u32,
    pub diff: StateDiff,
}

/// The answer of a branch (contract rule 15, `session` aside).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BranchReport {
    pub game: String,
    pub at: u32,
    pub until: u32,
    pub base_diverged: Option<Divergence>,
    pub first_divergence: Option<Divergence>,
    /// Both runs' state hashes at `until`.
    pub base_hash: String,
    pub branch_hash: String,
    pub diffs: Vec<TickDiff>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ui_rejected: Vec<UiRejected>,
}

fn refuse<T>(code: ErrorCode, message: impl Into<String>) -> Result<T, AgentError> {
    let (message, valid) = (message.into(), Vec::new());
    Err(AgentError {
        code,
        message,
        valid,
    })
}

/// The divergence at `tick` when the hashes differ (checked first) or the events do.
fn differ(tick: u32, hashes: bool, events: impl FnOnce() -> bool) -> Option<Divergence> {
    let what = if hashes {
        "hash"
    } else {
        events().then_some("events")?
    };
    Some(Divergence {
        tick,
        what: what.to_string(),
    })
}

/// The replay's hashes, after checking its game, version and lengths as `verify` does.
fn checked(entry: &GameEntry, replay: &GameReplay) -> Result<Vec<StateHash>, AgentError> {
    let bad = ErrorCode::Replay;
    if replay.game != entry.name {
        return refuse(
            bad,
            format!("the replay is for {:?}, not {:?}", replay.game, entry.name),
        );
    }
    supported(replay)?;
    let total = replay.inputs.len();
    if replay.hashes.len() != total || replay.events.len() != total {
        return refuse(bad, "inputs, hashes and events have different lengths");
    }
    let parse = |(t, h): (usize, &String)| {
        StateHash::from_hex(h).map_or_else(
            || refuse(bad, format!("hashes[{t}] is not 16 hex digits")),
            Ok,
        )
    };
    replay.hashes.iter().enumerate().map(parse).collect()
}

/// The branch's session at tick 0: the replay's config with every top-level key it lacks taken from the default (a
/// replay records a partial config as given), then changed by `sets`.
fn changed(
    entry: &GameEntry,
    replay: &GameReplay,
    sets: &[String],
) -> Result<Box<dyn DynSession>, AgentError> {
    let default: Value = serde_json::from_str(entry.default_config).or_else(|e| {
        refuse(
            ErrorCode::BadConfig,
            format!("the default config is not valid JSON: {e}"),
        )
    })?;
    let mut config = replay.config.clone();
    if let (Value::Object(c), Value::Object(d)) = (&mut config, default) {
        d.into_iter()
            .for_each(|(key, value)| _ = c.entry(key).or_insert(value));
    }
    apply_overrides(&mut config, sets).or_else(|e| refuse(ErrorCode::BadConfig, e.to_string()))?;
    let session = (entry.open)(config, replay.seed).map_err(|e| AgentError {
        message: format!("the changed config: {}", e.message),
        ..e
    })?;
    match &replay.launch {
        Some(launch) => session.relaunch(launch),
        None => Ok(session),
    }
}

/// Checks the request before any step and returns `until` and the window's length (rules 3 to 5 and 9).
fn bounds(spec: &BranchSpec, length: usize) -> Result<(u32, u32), AgentError> {
    let (limit, at, d) = (MAX_STEP_TICKS, spec.at, MAX_DIFF_TICKS);
    if length > limit as usize || spec.until.is_some_and(|u| u > limit) {
        return refuse(
            ErrorCode::Limit,
            format!("replay and until: at most {limit} ticks"),
        );
    }
    let lists = [spec.diff_at.len(), spec.watch.len(), spec.ignore.len()];
    if lists.iter().any(|l| *l > d) {
        return refuse(
            ErrorCode::Limit,
            format!("diff_at, watch and ignore hold at most {d} each"),
        );
    }
    let pointers = spec.watch.iter().chain(&spec.ignore);
    if let Some(p) = pointers
        .into_iter()
        .find(|p| !p.is_empty() && !p.starts_with('/'))
    {
        return refuse(
            ErrorCode::BadPointer,
            format!("pointer {p:?} must be empty or start with '/'"),
        );
    }
    let bad = |m: String| refuse(ErrorCode::BadInputs, m);
    let n = match (&spec.inputs, spec.ticks) {
        (None, None) => 0,
        (Some(StepInputs::Hold(_)), Some(n)) if n > 0 => n,
        (Some(StepInputs::PerTick(list)), n) if n.is_none_or(|n| n as usize == list.len()) => {
            u32::try_from(list.len()).unwrap_or(u32::MAX)
        }
        _ => return bad("ticks: at least 1 with held inputs, a list's length with a list".into()),
    };
    let (length, until) = (length as u32, spec.until.unwrap_or(length as u32));
    let end = u64::from(at) + u64::from(n);
    if until > length {
        return bad(format!(
            "until {until} is past the end of the replay at {length}"
        ));
    }
    if end > u64::from(until)
        || matches!(&spec.inputs, Some(StepInputs::PerTick(l)) if l.is_empty())
    {
        return bad(format!(
            "the change from {at} to {end} is empty or ends past {until}"
        ));
    }
    if at > 0 && !spec.sets.is_empty() && spec.inputs.is_none() {
        return bad("a config change starts at tick 0; give inputs to branch later".into());
    }
    match spec.diff_at.iter().find(|t| **t > until) {
        Some(t) => bad(format!("diff_at tick {t} is past until {until}")),
        None => Ok((until, n)),
    }
}

/// What the lockstep run has found so far, and how it compares: in state mode by `watch` and `ignore`, the latter
/// grown by rule 8b.
struct Found<'a> {
    spec: &'a BranchSpec,
    state: bool,
    ignore: Vec<String>,
    first: Option<Divergence>,
    diffs: Vec<TickDiff>,
}

impl Found<'_> {
    fn diff(
        &self,
        base: &dyn DynSession,
        branch: &dyn DynSession,
        limit: usize,
    ) -> Result<StateDiff, AgentError> {
        let (a, b) = (base.state_json()?, branch.state_json()?);
        Ok(diff(&a, &b, &self.spec.watch, &self.ignore, limit))
    }

    /// Checks the watched pointers on the tick-0 states and, under rule 8b, ignores what differs there.
    fn initial(
        &mut self,
        base: &dyn DynSession,
        branch: Option<&dyn DynSession>,
    ) -> Result<(), AgentError> {
        let a = base.state_json()?;
        let b = branch.map_or_else(|| Ok(a.clone()), |b| b.state_json())?;
        if let Some(w) = self
            .spec
            .watch
            .iter()
            .find(|w| a.pointer(w).is_none() && b.pointer(w).is_none())
        {
            let valid = a
                .as_object()
                .map(|o| o.keys().map(|k| format!("/{k}")).collect())
                .unwrap_or_default();
            let message = format!("watch pointer {w:?} names nothing in either tick-0 state");
            return Err(AgentError {
                code: ErrorCode::BadPointer,
                message,
                valid,
            });
        }
        if !self.spec.ignore_initial {
            return Ok(());
        }
        let (watch, ignore) = (&self.spec.watch, &self.spec.ignore);
        let all = diff(&a, &b, watch, ignore, usize::MAX);
        let covers =
            |w: &String, p: &str| w == p || p.is_empty() || w.starts_with(&format!("{p}/"));
        if let Some(w) = watch
            .iter()
            .find(|w| all.changes.iter().any(|c| covers(w, &c.pointer)))
        {
            return refuse(
                ErrorCode::BadInputs,
                format!("ignore_initial ignores all of watch pointer {w:?}"),
            );
        }
        self.ignore
            .extend(all.changes.into_iter().map(|c| c.pointer));
        let diff = diff(&a, &b, watch, ignore, MAX_DIFF_ENTRIES);
        self.diffs.push(TickDiff { tick: 0, diff });
        Ok(())
    }

    /// Compares both runs at `tick` and takes the diffs asked for there; `branch` is `None` while they are one run.
    fn compare(
        &mut self,
        tick: u32,
        base: &dyn DynSession,
        branch: Option<&dyn DynSession>,
    ) -> Result<(), AgentError> {
        let mut wanted = self.spec.diff_at.contains(&tick);
        if let (None, Some(b)) = (&self.first, branch) {
            let hashes = base.hash() != b.hash();
            self.first = match self.state {
                true if hashes && self.diff(base, b, 0)?.count > 0 => Some("state"),
                true => None,
                false if hashes => Some("hash"),
                false => (tick > 0 && base.last_events() != b.last_events()).then_some("events"),
            }
            .map(|what| Divergence {
                tick,
                what: what.to_string(),
            });
            wanted |= self.first.is_some();
        }
        if wanted && !(tick == 0 && self.spec.ignore_initial) {
            let diff = branch.map_or(Ok(StateDiff::default()), |b| {
                self.diff(base, b, MAX_DIFF_ENTRIES)
            })?;
            self.diffs.push(TickDiff { tick, diff });
        }
        Ok(())
    }
}

/// Runs the replay and its branch in lockstep to `until` (contract rules 6 to 10) and returns the report and the
/// branch session at `until`.
pub fn run(
    entry: &GameEntry,
    replay: &GameReplay,
    spec: &BranchSpec,
    progress: &dyn Progress,
) -> Result<(BranchReport, Box<dyn DynSession>), AgentError> {
    let hashes = checked(entry, replay)?;
    let (until, n) = bounds(spec, replay.inputs.len())?;
    let mut branch = match spec.sets.is_empty() {
        true => None,
        false => Some(changed(entry, replay, &spec.sets)?),
    };
    let mut base = open_replay(entry, replay)?;
    let state = !spec.watch.is_empty() || !spec.ignore.is_empty() || spec.ignore_initial;
    let (ignore, first, diffs) = (spec.ignore.clone(), None, Vec::new());
    let mut found = Found {
        spec,
        state,
        ignore,
        first,
        diffs,
    };
    if state {
        found.initial(base.as_ref(), branch.as_deref())?;
    }
    found.compare(0, base.as_ref(), branch.as_deref())?;
    let (mut base_diverged, mut ui_rejected, mut failed) = (None, Vec::new(), None);
    run_ticks(base.as_mut(), until, progress, |base, done| {
        if branch.is_none() && done == spec.at {
            branch = Some(base.fork());
        }
        let t = done as usize;
        let hash = base.step(&replay.inputs[t]);
        if base_diverged.is_none() {
            let events: &[EventRecord] = &replay.events[t];
            base_diverged = differ(done + 1, hash != hashes[t], || base.last_events() != events);
        }
        if let Some(b) = branch.as_mut() {
            let i = done
                .checked_sub(spec.at)
                .filter(|i| *i < n)
                .map(|i| i as usize);
            let replaced = i.and_then(|i| match spec.inputs.as_ref()? {
                StepInputs::Hold(held) => Some(*held),
                StepInputs::PerTick(list) => list.get(i).copied(),
            });
            b.step(&replaced.unwrap_or(replay.inputs[t]));
            if let (Some(_), Some(r)) = (replaced, b.ui_rejection()) {
                let reason = crate::widgets::reason(r);
                ui_rejected.push(UiRejected { tick: done, reason });
            }
        }
        failed = found.compare(done + 1, base, branch.as_deref()).err();
        failed.is_none()
    })?;
    if let Some(e) = failed {
        return Err(e);
    }
    let branch = branch.unwrap_or_else(|| base.fork());
    let report = BranchReport {
        game: entry.name.to_string(),
        at: spec.at,
        until,
        base_diverged,
        first_divergence: found.first,
        base_hash: base.hash().to_hex(),
        branch_hash: branch.hash().to_hex(),
        diffs: found.diffs,
        ui_rejected,
    };
    Ok((report, branch))
}
