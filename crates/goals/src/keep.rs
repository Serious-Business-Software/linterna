//! Kept replays (rule 19): which runs of the final evaluation the report keeps, and their re-runs with recording.

use crate::error::GoalsError;
use crate::evaluate::Evaluation;
use crate::file::MetricSpec;
use crate::metrics::category_name;
use crate::record::RunRecord;
use crate::resolve::ResolvedFile;
use crate::runner::GoalRunner;
use crate::stats::{Estimate, percentile};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// At most this many replays per report; further kept runs are named without one.
pub const KEEP_LIMIT: usize = 64;

/// A kept run: its profile, run index, stop tick and why it was kept, with its replay's path relative to the report's
/// folder once written (`None` past the limit).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kept {
    pub profile: String,
    pub run: u32,
    pub stop_tick: u32,
    pub reasons: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

/// One rule-19 group: a reason and the records it keeps, of one profile.
type Group<'a> = (String, Vec<&'a RunRecord>);

/// The run nearest the median of each `TimeTo` metric a goal reads (ties to the lower index).
fn medians<'a>(file: &ResolvedFile, records: &[&'a RunRecord]) -> Vec<Group<'a>> {
    let mut metrics: Vec<u16> = file.goals.iter().map(|g| g.metric).collect();
    metrics.sort_unstable();
    metrics.dedup();
    let specs: Vec<&MetricSpec> = file.file.metrics.values().collect();
    let mut out = Vec::new();
    for m in metrics.into_iter().map(usize::from) {
        if !matches!(specs[m], MetricSpec::TimeTo(_)) {
            continue;
        }
        let values: Vec<Option<i64>> = records.iter().map(|r| r.metrics[m]).collect();
        let nearest = match percentile(&values, 50, true).estimate {
            Estimate::At(v) => records
                .iter()
                .filter(|r| r.metrics[m].is_some())
                .min_by_key(|r| (r.metrics[m].map(|x| x.abs_diff(v)), r.run)),
            Estimate::NotReached => records.iter().find(|r| r.metrics[m].is_none()),
            Estimate::NoData => None,
        };
        out.push((
            format!("nearest the median of {}", file.metric_names[m]),
            nearest.into_iter().copied().collect(),
        ));
    }
    out
}

/// The three lowest-index runs of each value of each `Category` metric, of each stop and of the tick limit. The values
/// come from `all`, every record of the evaluation, so each profile has the same groups in the same order (a value a
/// profile never saw is an empty group).
fn firsts<'a>(file: &ResolvedFile, records: &[&'a RunRecord], all: &[RunRecord]) -> Vec<Group<'a>> {
    let mut out = Vec::new();
    let three = |keep: &dyn Fn(&RunRecord) -> bool| {
        records
            .iter()
            .filter(|r| keep(r))
            .take(3)
            .copied()
            .collect::<Vec<_>>()
    };
    for (m, spec) in file.file.metrics.values().enumerate() {
        let MetricSpec::Category { names, .. } = spec else {
            continue;
        };
        let mut values: Vec<i64> = all.iter().filter_map(|r| r.metrics[m]).collect();
        values.sort_unstable();
        values.dedup();
        for v in values {
            let reason = format!("{} is {}", file.metric_names[m], category_name(names, v));
            out.push((reason, three(&|r| r.metrics[m] == Some(v))));
        }
    }
    let stops = file.file.run.stops.len() as u16;
    for s in 0..=stops {
        let reason = match s == stops {
            true => "stopped by the tick limit".to_string(),
            false => format!("stopped by stops[{s}]"),
        };
        out.push((reason, three(&|r| r.stopped_by == s)));
    }
    out
}

/// The kept runs of `e`, in rule 19's order: the list's groups in turn, each over the run profiles in order. A run kept
/// for several reasons appears once, where it was first kept, with every reason.
pub fn select(file: &ResolvedFile, e: &Evaluation) -> Vec<Kept> {
    let names: Vec<&String> = file.file.profiles.keys().collect();
    let mut groups: Vec<Vec<Group>> = Vec::new();
    for &p in &file.run_profiles {
        let records: Vec<&RunRecord> = e.records.iter().filter(|r| r.profile == p).collect();
        let mut all = medians(file, &records);
        all.extend(firsts(file, &records, &e.records));
        groups.push(all);
    }
    let mut kept: Vec<Kept> = Vec::new();
    for g in 0..groups.first().map_or(0, Vec::len) {
        for profile in &groups {
            let (reason, records) = &profile[g];
            for r in records {
                let profile = names[usize::from(r.profile)].clone();
                match kept
                    .iter_mut()
                    .find(|k| k.profile == profile && k.run == r.run)
                {
                    Some(k) => k.reasons.push(reason.clone()),
                    None => kept.push(Kept {
                        profile,
                        run: r.run,
                        stop_tick: r.ticks,
                        reasons: vec![reason.clone()],
                        path: None,
                    }),
                }
            }
        }
    }
    kept
}

/// Re-runs the first `KEEP_LIMIT` kept runs with recording into `dir/replays/` and sets their paths; a re-run whose
/// final hash differs from its record's is `GoalsError::Nondeterministic`.
pub fn write_replays(
    file: &ResolvedFile,
    runner: &GoalRunner,
    e: &Evaluation,
    kept: &mut [Kept],
    dir: &Path,
) -> Result<(), GoalsError> {
    let folder = dir.join("replays");
    std::fs::create_dir_all(&folder).map_err(|err| GoalsError::File {
        path: folder.display().to_string(),
        reason: err.to_string(),
    })?;
    let names: Vec<&String> = file.file.profiles.keys().collect();
    for k in kept.iter_mut().take(KEEP_LIMIT) {
        let profile = names.iter().position(|n| **n == k.profile).unwrap_or(0) as u16;
        let path = format!("replays/{}-{}.json", k.profile, k.run);
        let stored = e
            .records
            .iter()
            .find(|r| r.profile == profile && r.run == k.run);
        // A panic in the game while recording is the run's panic, as in the run itself (rule 8).
        let replay = || (runner.replay)(file, &e.candidate, profile, k.run, &dir.join(&path));
        let again = std::panic::catch_unwind(std::panic::AssertUnwindSafe(replay)).map_err(
            |payload| GoalsError::RunPanicked {
                candidate: stored.map_or(0, |r| r.candidate),
                profile,
                run: k.run,
                message: crate::exec::panic_message(payload.as_ref()),
            },
        )??;
        if stored.is_none_or(|r| r.final_hash != again.final_hash) {
            return Err(GoalsError::Nondeterministic { run: k.run });
        }
        k.path = Some(path);
    }
    Ok(())
}
