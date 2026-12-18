//! Rule 2's checks of goals, parameters, the budget and heat maps, and goals converted to internal units.

use crate::file::{GoalsFile, HeatMapSpec, MetricSpec, Predicate, Stat, Target, Unit};
use crate::param::{Encoding, ParamKind, decimal};
use crate::resolve::{ResolvedGoal, check_pointer};
use serde_json::Value;

/// The most parameters a file may tune (rule 2).
pub const MAX_PARAMS: usize = 16;
/// `runs_per_eval` and an evaluation's run count lie in `MIN_RUNS..=MAX_RUNS` (rule 2).
pub const MIN_RUNS: u32 = 16;
pub const MAX_RUNS: u32 = 1_000_000;

/// The file's goals with profile and metric numbers and every number in internal units (seconds become ticks, and a
/// rate's predicate on a time metric is in seconds), reporting what does not fit through `bad`.
pub(crate) fn resolve_goals(
    file: &GoalsFile,
    metric_names: &[String],
    tick_rate: u32,
    bad: &mut dyn FnMut(String, &str),
) -> Vec<ResolvedGoal> {
    let profile_names: Vec<&String> = file.profiles.keys().collect();
    let mut goals = Vec::new();
    for (i, goal) in file.goals.iter().enumerate() {
        let field = |part: &str| format!("goals[{i}].{part}");
        let profile = profile_names.iter().position(|p| **p == goal.profile);
        let metric = metric_names.iter().position(|m| *m == goal.metric);
        if profile.is_none() {
            bad(field("profile"), "names no profile in `profiles`");
        } else if file
            .players
            .iter()
            .all(|s| s.profile.as_ref().is_some_and(|p| *p != goal.profile))
        {
            bad(
                field("profile"),
                "every bot slot names another profile, so no run plays this one",
            );
        }
        let Some(metric) = metric else {
            bad(field("metric"), "names no metric in `metrics`");
            continue;
        };
        if let Err((part, reason)) = fit(&goal.stat, goal.unit, &file.metrics[&goal.metric]) {
            bad(field(part), &reason);
        }
        if matches!(goal.target, Target::Between(lo, hi) if lo > hi) {
            bad(field("target"), "the bounds are out of order");
        }
        let time = matches!(file.metrics[&goal.metric], MetricSpec::TimeTo(_));
        let to_ticks =
            |v: i64| match goal.unit == Unit::Seconds || (time && goal.unit == Unit::PerMille) {
                true => v.saturating_mul(i64::from(tick_rate)),
                false => v,
            };
        let target = match goal.target {
            t if goal.unit != Unit::Seconds => t,
            Target::Between(lo, hi) => Target::Between(to_ticks(lo), to_ticks(hi)),
            Target::AtMost(x) => Target::AtMost(to_ticks(x)),
            Target::AtLeast(x) => Target::AtLeast(to_ticks(x)),
        };
        let stat = match &goal.stat {
            Stat::Rate(Predicate::AtLeast(x)) => Stat::Rate(Predicate::AtLeast(to_ticks(*x))),
            Stat::Rate(Predicate::AtMost(x)) => Stat::Rate(Predicate::AtMost(to_ticks(*x))),
            Stat::Rate(Predicate::Equals(x)) => Stat::Rate(Predicate::Equals(to_ticks(*x))),
            other => other.clone(),
        };
        goals.push(ResolvedGoal {
            name: goal.name.clone(),
            profile: profile.unwrap_or(0) as u16,
            metric: metric as u16,
            stat,
            target,
            unit: goal.unit,
            weight: goal.weight,
        });
    }
    if file.goals.is_empty() {
        bad("goals".into(), "at least one goal is needed");
    }
    goals
}

/// Parameters, the budget (with `profiles`, rule 22a's `P`) and heat maps.
pub(crate) fn check_tuning(
    file: &GoalsFile,
    config: &Value,
    profiles: u64,
    bad: &mut dyn FnMut(String, &str),
) {
    check_params(file, config, bad);
    check_budget(file, profiles, bad);
    for (i, map) in file.report.heat_maps.iter().enumerate() {
        if !crate::resolve::plain_name(&map.name) {
            bad(
                format!("report.heat_maps[{i}].name"),
                crate::resolve::PLAIN_NAME,
            );
        }
        if let Some(reason) = check_heat_map(map) {
            bad(format!("report.heat_maps[{i}]"), &reason);
        }
    }
}

/// Whether a goal's statistic and unit fit its metric (rule 2), or the part that does not and why.
fn fit(stat: &Stat, unit: Unit, metric: &MetricSpec) -> Result<(), (&'static str, String)> {
    let time = matches!(metric, MetricSpec::TimeTo(_));
    let category = match metric {
        MetricSpec::Category { names, .. } => Some(names),
        _ => None,
    };
    match stat {
        Stat::Percentile(p) if !(1..=99).contains(p) => {
            Err(("stat", "a percentile is 1 to 99".into()))
        }
        Stat::Mean if time => Err((
            "stat",
            "a mean is refused on a time_to metric (runs that never reach it have no time)".into(),
        )),
        Stat::Percentile(_) | Stat::Mean if category.is_some() => {
            Err(("stat", "a category metric takes a rate".into()))
        }
        Stat::Rate(Predicate::Reached) if !time => {
            Err(("stat", "`reached` needs a time_to metric".into()))
        }
        Stat::Rate(Predicate::Is(name)) => match category {
            Some(names) if names.contains_key(name) => fit_unit(unit, Unit::PerMille, &[]),
            Some(_) => Err((
                "stat",
                format!("{name:?} is not one of the metric's category names"),
            )),
            None => Err(("stat", "`is` needs a category metric".into())),
        },
        Stat::Rate(_) if category.is_some() => Err(("stat", "a category metric takes `is`".into())),
        Stat::Rate(_) => fit_unit(unit, Unit::PerMille, &[]),
        _ if time => fit_unit(unit, Unit::Ticks, &[Unit::Seconds]),
        _ => fit_unit(unit, Unit::Count, &[Unit::Raw]),
    }
}

fn fit_unit(unit: Unit, want: Unit, also: &[Unit]) -> Result<(), (&'static str, String)> {
    match unit == want || also.contains(&unit) {
        true => Ok(()),
        false => Err((
            "unit",
            format!("this statistic is in {want:?} units, not {unit:?}"),
        )),
    }
}

/// Rule 2's parameter checks: at most 16, pointers that exist and do not repeat, grids, and encodings.
fn check_params(file: &GoalsFile, config: &Value, bad: &mut dyn FnMut(String, &str)) {
    if file.params.len() > MAX_PARAMS {
        bad("params".into(), "at most 16 parameters");
    }
    for (i, param) in file.params.iter().enumerate() {
        let field = |part: &str| format!("params[{i}].{part}");
        if config.pointer(&param.pointer).is_none() {
            bad(field("pointer"), "no such field in the base config");
        }
        if file.params[..i].iter().any(|p| p.pointer == param.pointer) {
            bad(field("pointer"), "repeats an earlier parameter");
        }
        match (param.kind, param.encoding) {
            (ParamKind::Fx, None) => bad(
                field("encoding"),
                "an fx parameter needs \"raw\" or \"decimal\"",
            ),
            (ParamKind::Int, Some(_)) => {
                bad(field("encoding"), "an int parameter takes no encoding")
            }
            (_, Some(Encoding::Raw | Encoding::Decimal)) | (ParamKind::Int, None) => {}
        }
        if let Err(reason) = param.grid() {
            bad(field("grid"), &reason);
        }
    }
}

/// Rule 2's budget checks, with `profiles` the number of profiles the goals name (rule 22a's `P`).
fn check_budget(file: &GoalsFile, profiles: u64, bad: &mut dyn FnMut(String, &str)) {
    let n = file.budget.runs_per_eval;
    if !(MIN_RUNS..=MAX_RUNS).contains(&n) {
        bad("budget.runs_per_eval".into(), "must be 16 to 1000000");
    }
    if file.budget.jobs == Some(0) {
        bad("budget.jobs".into(), "must be at least 1");
    }
    if file.params.is_empty() {
        return;
    }
    // A tune's held-out evaluation runs `2 * runs_per_eval` per profile (rule 24), which rule 2 bounds too.
    if n > MAX_RUNS / 2 {
        bad(
            "budget.runs_per_eval".into(),
            "must be at most 500000 in a file with parameters (its held-out runs are twice that)",
        );
    }
    let minimum = 5 * u64::from(n) * profiles;
    match file.budget.max_runs {
        None => bad(
            "budget.max_runs".into(),
            "a file with parameters needs a run budget",
        ),
        Some(max) if max < minimum => {
            let reason = format!(
                "must be at least {minimum}: the base evaluation plus the held-out reserve"
            );
            bad("budget.max_runs".into(), &reason);
        }
        Some(_) => {}
    }
}

/// A heat map needs a positive decimal cell size, ordered bounds and a valid pointer.
fn check_heat_map(map: &HeatMapSpec) -> Option<String> {
    let positive = |s: &str| decimal(s).is_ok_and(|(v, _)| v > 0);
    if !positive(&map.cell) {
        return Some(format!("cell {:?} is not a positive decimal", map.cell));
    }
    if let Some([lo, hi]) = &map.bounds {
        let read = |s: &String| decimal(s).map(|(v, p)| v * 10i64.pow(9 - p));
        for axis in 0..2 {
            match (read(&lo[axis]), read(&hi[axis])) {
                (Ok(a), Ok(b)) if a < b => {}
                _ => return Some("bounds must be decimals with min below max".into()),
            }
        }
    }
    map.pointer.as_deref().and_then(|p| check_pointer(p).err())
}
