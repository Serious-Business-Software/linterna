//! The tuner (rules 22 and 23): a sweep of each parameter's ends, then a pattern search on the grids with screening
//! on a quarter of the runs and confirmation on all of them, every comparison on the same run range.

use crate::error::GoalsError;
use crate::evaluate::{Evaluation, assemble, evaluate};
use crate::exec::Executor;
use crate::param::Candidate;
use crate::resolve::ResolvedFile;
use crate::runner::GoalRunner;
use crate::status::Status;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// Which part of the search asked for an evaluation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Base,
    Sweep,
    Screen,
    Confirm,
}

/// One evaluation the tuner asked for, as the search log lists it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TuneStep {
    /// The candidate's number, in the order candidates were first proposed (the base is 0).
    pub number: u32,
    pub candidate: Candidate,
    pub phase: Phase,
    /// The run indices `[start, end)`.
    pub range: [u32; 2],
    /// `None` for a candidate `init` refused (infinite loss, never run).
    pub loss: Option<u64>,
    pub statuses: Vec<Status>,
    /// Reused from an earlier evaluation of the same candidate (a prefix of its runs), at no cost.
    pub cached: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refused: Option<String>,
}

/// Why the search stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StopReason {
    /// Every step size reached 0.
    Converged,
    /// Every goal was Met at the current point on the full range.
    AllMet,
}

/// The search's outcome.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TuneResult {
    pub chosen: Candidate,
    pub number: u32,
    /// The chosen candidate on runs `0..n`.
    pub evaluation: Evaluation,
    /// The base config on runs `0..n`.
    pub base: Evaluation,
    pub stop: StopReason,
}

/// What an evaluation request gave.
enum Outcome {
    Refused,
    Done(Evaluation),
}

/// The order moves and points compare by (rule 16's: loss, then fewer Missed, then fewer Uncertain); refused is worst.
fn key(o: &Outcome) -> (u64, u32, u32) {
    match o {
        Outcome::Refused => (u64::MAX, u32::MAX, u32::MAX),
        Outcome::Done(e) => {
            let count = |s: Status| e.goals.iter().filter(|g| g.status == s).count() as u32;
            (e.loss, count(Status::Missed), count(Status::Uncertain))
        }
    }
}

struct Tuner<'a> {
    file: &'a ResolvedFile,
    runner: &'a GoalRunner,
    exec: &'a mut dyn Executor,
    log: &'a mut dyn FnMut(&TuneStep),
    numbers: BTreeMap<Candidate, u32>,
    /// Per candidate: refused with a reason, or its records on runs `0..end`.
    done: BTreeMap<Candidate, Result<(u32, Evaluation), String>>,
    /// Per parameter: the grid position nearest the base value, and whether the base value is exactly that one.
    nearest: Vec<(u32, bool)>,
    last: Vec<u32>,
}

impl Tuner<'_> {
    /// Writes a parameter whose position is exactly its base value as `None`, so one config has one candidate.
    fn canonical(&self, mut c: Candidate) -> Candidate {
        for (p, pos) in c.positions.iter_mut().enumerate() {
            if *pos == Some(self.nearest[p].0) && self.nearest[p].1 {
                *pos = None;
            }
        }
        c
    }

    /// Evaluates `c` on runs `0..end`, reusing (a prefix of) its earlier runs, and logs the request.
    fn eval(&mut self, c: &Candidate, phase: Phase, end: u32) -> Result<Outcome, GoalsError> {
        let fresh = self.numbers.len() as u32;
        let number = *self.numbers.entry(c.clone()).or_insert(fresh);
        if !self.done.contains_key(c)
            && let Err(reason) = (self.runner.accepts)(self.file, c)
        {
            self.done.insert(c.clone(), Err(reason));
        }
        let (outcome, cached, refused) = match self.done.get(c) {
            Some(Err(reason)) => (Outcome::Refused, number != fresh, Some(reason.clone())),
            Some(Ok((have, e))) if *have >= end => {
                let prefix = e.records.iter().filter(|r| r.run < end).cloned().collect();
                (Outcome::Done(assemble(self.file, c, prefix)?), true, None)
            }
            other => {
                let (start, mut records) = match other {
                    Some(Ok((have, e))) => (*have, e.records.clone()),
                    _ => (0, Vec::new()),
                };
                let more = evaluate(self.file, self.runner, self.exec, c, start..end)?;
                records.extend(more.records);
                let e = assemble(self.file, c, records)?;
                self.done.insert(c.clone(), Ok((end, e.clone())));
                (Outcome::Done(e), false, None)
            }
        };
        let (loss, statuses) = match &outcome {
            Outcome::Refused => (None, Vec::new()),
            Outcome::Done(e) => (Some(e.loss), e.goals.iter().map(|g| g.status).collect()),
        };
        (self.log)(&TuneStep {
            number,
            candidate: c.clone(),
            phase,
            range: [0, end],
            loss,
            statuses,
            cached,
            refused,
        });
        Ok(outcome)
    }
}

/// Per parameter: the grid position nearest the base config's value, and whether it is exact.
fn nearest(file: &ResolvedFile) -> Result<Vec<(u32, bool)>, GoalsError> {
    let base = file.file.config.clone().unwrap_or(Value::Null);
    let mut out = Vec::new();
    for (i, param) in file.file.params.iter().enumerate() {
        let grid = param
            .grid()
            .map_err(|e| GoalsError::invalid(format!("params[{i}]"), e))?;
        let at = base.pointer(&param.pointer).and_then(|v| grid.nearest(v));
        out.push(at.ok_or_else(|| {
            let reason = "the base config's value there is not a number the grid can place";
            GoalsError::invalid(format!("params[{i}].pointer"), reason)
        })?);
    }
    Ok(out)
}

/// Tunes the file's parameters (rule 22), calling `log` with every evaluation the search asks for.
pub fn tune(
    file: &ResolvedFile,
    runner: &GoalRunner,
    exec: &mut dyn Executor,
    log: &mut dyn FnMut(&TuneStep),
) -> Result<TuneResult, GoalsError> {
    let params = file.file.params.len();
    let mut last = Vec::new();
    for (i, p) in file.file.params.iter().enumerate() {
        let grid = p
            .grid()
            .map_err(|e| GoalsError::invalid(format!("params[{i}]"), e))?;
        last.push(grid.len() - 1);
    }
    let mut t = Tuner {
        file,
        runner,
        exec,
        log,
        numbers: BTreeMap::new(),
        done: BTreeMap::new(),
        nearest: nearest(file)?,
        last,
    };
    let n = file.file.budget.runs_per_eval;
    let q = (n / 4).max(4);
    let base = Candidate::base(params);
    let Outcome::Done(base_n) = t.eval(&base, Phase::Base, n)? else {
        return Err(GoalsError::invalid(
            "config",
            "the base config is refused by the game",
        ));
    };
    // (b) The sweep: each parameter's grid ends on 0..q; widest spread of loss first, ties in file order.
    let mut order = Vec::new();
    let swept: Vec<usize> = (0..params).filter(|p| t.last[*p] > 0).collect();
    for p in swept {
        let mut ends = [0u64; 2];
        for (i, at) in [0, t.last[p]].into_iter().enumerate() {
            let mut c = base.clone();
            c.positions[p] = Some(at);
            let c = t.canonical(c);
            ends[i] = key(&t.eval(&c, Phase::Sweep, q)?).0;
        }
        order.push((ends[0].abs_diff(ends[1]), p));
    }
    order.sort_by_key(|(spread, p)| (std::cmp::Reverse(*spread), *p));
    // (c) The pattern search from the base.
    let mut step: Vec<u32> = t
        .last
        .iter()
        .map(|l| if *l > 0 { (l / 4).max(1) } else { 0 })
        .collect();
    let (mut current, mut current_n) = (base.clone(), base_n.clone());
    let all_met = |e: &Evaluation| e.goals.iter().all(|g| g.status == Status::Met);
    let stop = loop {
        if all_met(&current_n) {
            break StopReason::AllMet;
        }
        if step.iter().all(|s| *s == 0) {
            break StopReason::Converged;
        }
        let mut moved = false;
        for &(_, p) in &order {
            if step[p] == 0 {
                continue;
            }
            let at = current.positions[p].unwrap_or(t.nearest[p].0);
            let mut best: Option<((u64, u32, u32), Candidate)> = None;
            for to in [at.saturating_sub(step[p]), (at + step[p]).min(t.last[p])] {
                let mut c = current.clone();
                c.positions[p] = Some(to);
                let c = t.canonical(c);
                if c == current {
                    continue;
                }
                let k = key(&t.eval(&c, Phase::Screen, q)?);
                if best.as_ref().is_none_or(|(b, _)| k < *b) {
                    best = Some((k, c));
                }
            }
            let Some((k, c)) = best else { continue };
            if k < key(&t.eval(&current, Phase::Screen, q)?) {
                let confirmed = t.eval(&c, Phase::Confirm, n)?;
                if key(&confirmed) < key(&Outcome::Done(current_n.clone())) {
                    if let Outcome::Done(e) = confirmed {
                        (current, current_n, moved) = (c, e, true);
                    }
                    if all_met(&current_n) {
                        break;
                    }
                }
            }
        }
        if !moved {
            step.iter_mut().for_each(|s| *s /= 2);
        }
    };
    Ok(TuneResult {
        number: t.numbers[&current],
        chosen: current,
        evaluation: current_n,
        base: base_n,
        stop,
    })
}
