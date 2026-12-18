//! A goal's result over one candidate's runs, its status against the target, and the candidate's loss (rules 13 to
//! 16).

use crate::GoalsError;
use crate::file::{MetricSpec, Predicate, Stat, Target};
use crate::rates::{rate, wilson};
use crate::record::RunRecord;
use crate::resolve::{ResolvedFile, ResolvedGoal};
use crate::stats::{Bound, Estimate, Summary, mean, percentile};
use serde::{Deserialize, Serialize};

/// Fewer runs than this (of the goal's profile) leave a goal Uncertain (rule 15).
pub const MIN_GOAL_RUNS: u32 = 16;

/// How a goal's interval compares with its target (rule 15).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Met,
    Missed,
    Uncertain,
}

/// One goal's statistic over one candidate's runs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoalResult {
    pub estimate: Estimate,
    pub interval: [Bound; 2],
    pub status: Status,
    /// The goal's runs: for a rate all of them, else those with a value (censored ones included).
    pub runs: u32,
    pub censored: u32,
    pub missing: u32,
    /// Why the result has no data although runs had values (a `Mean` value past `2^40`, naming the run).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
}

/// A candidate's rank in a tune: lower loss first, then fewer Missed goals, fewer Uncertain ones, and the lower
/// candidate number (rules 16 and 23). The derived order compares the fields in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Score {
    pub loss: u64,
    pub missed: u32,
    pub uncertain: u32,
    pub candidate: u32,
}

impl Score {
    /// The score of candidate `candidate` from its goal results (in the file's goal order).
    pub fn of(candidate: u32, file: &ResolvedFile, results: &[GoalResult]) -> Score {
        let count = |s: Status| results.iter().filter(|r| r.status == s).count() as u32;
        Score {
            loss: loss(file, results),
            missed: count(Status::Missed),
            uncertain: count(Status::Uncertain),
            candidate,
        }
    }
}

/// The target's range, unbounded sides at the extremes of `i128`.
fn range(target: &Target) -> (i128, i128) {
    match *target {
        Target::Between(lo, hi) => (lo.into(), hi.into()),
        Target::AtMost(x) => (i128::MIN, x.into()),
        Target::AtLeast(x) => (x.into(), i128::MAX),
    }
}

/// Met when the whole interval lies in the target, Missed when it lies wholly outside on one side, else Uncertain;
/// `NotReached` is above every number and `Open` is unbounded (rule 15).
pub fn status_of(interval: &[Bound; 2], target: &Target) -> Status {
    let value = |b: Bound, open: i128| match b {
        Bound::Open => open,
        Bound::At(v) => i128::from(v),
        Bound::NotReached => i128::MAX,
    };
    let (lower, upper) = (value(interval[0], i128::MIN), value(interval[1], i128::MAX));
    let (lo, hi) = range(target);
    if lower >= lo && upper <= hi {
        Status::Met
    } else if upper < lo || lower > hi {
        Status::Missed
    } else {
        Status::Uncertain
    }
}

/// A goal's miss in thousandths of the target's scale, capped at 1000 (rule 16): 0 inside the target, else the
/// distance to the nearest bound over the width (`Between`) or the bound's magnitude, at least 1. `NotReached`
/// counts as `tick_limit + 1`; `NoData` as 1000.
pub fn miss(estimate: &Estimate, target: &Target, tick_limit: u32) -> u64 {
    let v = match *estimate {
        Estimate::At(v) => i128::from(v),
        Estimate::NotReached => i128::from(tick_limit) + 1,
        Estimate::NoData => return 1000,
    };
    let (lo, hi) = range(target);
    let distance = if v < lo { lo - v } else { (v - hi).max(0) };
    let scale = match *target {
        Target::Between(lo, hi) => i128::from(hi) - i128::from(lo),
        Target::AtMost(x) | Target::AtLeast(x) => i128::from(x).abs(),
    };
    (distance * 1000 / scale.max(1)).min(1000) as u64
}

/// The candidate's loss: the sum over goals of `weight * miss` (rule 16), `results` in the file's goal order.
pub fn loss(file: &ResolvedFile, results: &[GoalResult]) -> u64 {
    let each = file.goals.iter().zip(results);
    each.map(|(g, r)| u64::from(g.weight) * miss(&r.estimate, &g.target, file.max_ticks))
        .sum()
}

/// The goal's result over `records` (those of the goal's profile are used, in order). A goal naming a metric the
/// file or a record lacks has no data and says why in its warning; [`try_goal_result`] makes that an error.
pub fn goal_result(file: &ResolvedFile, goal: &ResolvedGoal, records: &[RunRecord]) -> GoalResult {
    try_goal_result(file, goal, records).unwrap_or_else(|e| GoalResult {
        estimate: Estimate::NoData,
        interval: [Bound::Open; 2],
        status: Status::Uncertain,
        runs: 0,
        censored: 0,
        missing: 0,
        warning: Some(e.to_string()),
    })
}

/// [`goal_result`], or an error when the goal names a metric the file or a record lacks.
pub fn try_goal_result(
    file: &ResolvedFile,
    goal: &ResolvedGoal,
    records: &[RunRecord],
) -> Result<GoalResult, GoalsError> {
    let index = usize::from(goal.metric);
    let lacking = |what: &str| GoalsError::Invalid {
        field: format!("goals[{}].metric", goal.name),
        reason: format!("metric {index} is not in the {what}"),
    };
    let name = file
        .metric_names
        .get(index)
        .ok_or_else(|| lacking("file"))?;
    let spec = file.file.metrics.get(name).ok_or_else(|| lacking("file"))?;
    let runs: Vec<&RunRecord> = records
        .iter()
        .filter(|r| r.profile == goal.profile)
        .collect();
    let values = runs
        .iter()
        .map(|r| {
            r.metrics
                .get(index)
                .copied()
                .ok_or_else(|| lacking("records"))
        })
        .collect::<Result<Vec<Option<i64>>, GoalsError>>()?;
    let censoring = matches!(spec, MetricSpec::TimeTo(_));
    let mut warning = None;
    let summary = match &goal.stat {
        Stat::Percentile(p) => percentile(&values, *p, censoring),
        Stat::Mean => mean(&values).unwrap_or_else(|i| {
            warning = Some(format!(
                "run {} has a value outside -2^40..=2^40",
                runs[i].run
            ));
            Summary {
                estimate: Estimate::NoData,
                interval: [Bound::Open; 2],
                runs: 0,
                censored: 0,
                missing: 0,
            }
        }),
        Stat::Rate(predicate) => rate_summary(spec, predicate, &values, censoring),
    };
    let enough = summary.runs >= MIN_GOAL_RUNS;
    let status = match summary.estimate {
        Estimate::NoData => Status::Uncertain,
        _ if !enough => Status::Uncertain,
        _ => status_of(&summary.interval, &goal.target),
    };
    Ok(GoalResult {
        estimate: summary.estimate,
        interval: summary.interval,
        status,
        runs: summary.runs,
        censored: summary.censored,
        missing: summary.missing,
        warning,
    })
}

/// A rate's summary: every run counts in `n`, and a run without a value never matches (rule 14).
fn rate_summary(
    spec: &MetricSpec,
    predicate: &Predicate,
    values: &[Option<i64>],
    censoring: bool,
) -> Summary {
    let named = |name: &str| match spec {
        MetricSpec::Category { names, .. } => names.get(name).copied(),
        _ => None,
    };
    let matches = |v: i64| match predicate {
        Predicate::Reached => true,
        Predicate::AtLeast(x) => v >= *x,
        Predicate::AtMost(x) => v <= *x,
        Predicate::Equals(x) => v == *x,
        Predicate::Is(name) => named(name) == Some(v),
    };
    let n = values.len() as u32;
    let absent = values.iter().filter(|v| v.is_none()).count() as u32;
    let x = values.iter().flatten().filter(|v| matches(**v)).count() as u32;
    let (censored, missing) = if censoring { (absent, 0) } else { (0, absent) };
    let no_data = n == 0 || (!censoring && absent == n);
    let [lo, hi] = wilson(x, n);
    Summary {
        estimate: if no_data {
            Estimate::NoData
        } else {
            Estimate::At(rate(x, n))
        },
        interval: if no_data {
            [Bound::Open; 2]
        } else {
            [Bound::At(lo), Bound::At(hi)]
        },
        runs: n,
        censored,
        missing,
    }
}
