//! Difficulty curves (rule 18): per profile, the per-mille of runs whose progress at the stop is at least each value,
//! and the stop reasons of the runs that ended at each value.

use crate::file::MetricSpec;
use crate::rates::rate;
use crate::record::RunRecord;
use crate::resolve::ResolvedFile;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// At most this many points per curve, evenly sampled with both ends kept.
pub const MAX_POINTS: usize = 256;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Curve {
    pub profile: String,
    pub metric: String,
    pub runs: u32,
    /// `(p, per-mille of runs with progress at least p)`, `p` rising from the lowest value seen to the highest.
    pub points: Vec<(i64, u32)>,
    /// Per progress value seen: how many runs ended there by each stop (`stops[i]` or `tick limit`).
    pub stops: Vec<(i64, Vec<(String, u32)>)>,
}

impl Curve {
    /// The curve of `records` (one profile's), whose file has `stops` stops before the tick limit.
    pub fn build(profile: &str, metric: &str, records: &[RunRecord], stops: usize) -> Curve {
        let mut values: Vec<i64> = records.iter().filter_map(|r| r.progress).collect();
        values.sort_unstable();
        let n = records.len() as u32;
        let points = match (values.first(), values.last()) {
            (Some(&lo), Some(&hi)) => {
                // In `i128`, so values at the ends of `i64` neither overflow nor wrap.
                let span = hi.abs_diff(lo);
                let count = span.saturating_add(1).min(MAX_POINTS as u64);
                let at = |i: u64| {
                    let step = match count == span.saturating_add(1) {
                        true => u128::from(i),
                        false => u128::from(i) * u128::from(span) / u128::from(count - 1),
                    };
                    (i128::from(lo) + step as i128) as i64
                };
                let reaching = |p: i64| (values.len() - values.partition_point(|v| *v < p)) as u32;
                (0..count)
                    .map(|i| (at(i), rate(reaching(at(i)), n) as u32))
                    .collect()
            }
            _ => Vec::new(),
        };
        let mut ended: BTreeMap<i64, BTreeMap<u16, u32>> = BTreeMap::new();
        for r in records {
            if let Some(p) = r.progress {
                *ended.entry(p).or_default().entry(r.stopped_by).or_default() += 1;
            }
        }
        let label = |s: u16| match usize::from(s) >= stops {
            true => "tick limit".to_string(),
            false => format!("stops[{s}]"),
        };
        let stops = ended
            .into_iter()
            .map(|(p, by)| (p, by.into_iter().map(|(s, k)| (label(s), k)).collect()))
            .collect();
        Curve {
            profile: profile.to_string(),
            metric: metric.to_string(),
            runs: n,
            points,
            stops,
        }
    }
}

/// The curves of the file's `Progress` metric, one per run profile in order; none without one.
pub fn curves(file: &ResolvedFile, records: &[RunRecord]) -> Vec<Curve> {
    let Some(m) = file
        .file
        .metrics
        .values()
        .position(|m| matches!(m, MetricSpec::Progress(_)))
    else {
        return Vec::new();
    };
    let names: Vec<&String> = file.file.profiles.keys().collect();
    let stops = file.file.run.stops.len();
    let each = file.run_profiles.iter().map(|&p| {
        let mine: Vec<RunRecord> = records.iter().filter(|r| r.profile == p).cloned().collect();
        Curve::build(names[usize::from(p)], &file.metric_names[m], &mine, stops)
    });
    each.collect()
}

/// A CSV field, quoted when it holds a comma, quote or line break.
fn field(s: &str) -> String {
    match s.contains([',', '"', '\n', '\r']) {
        true => format!("\"{}\"", s.replace('"', "\"\"")),
        false => s.to_string(),
    }
}

/// `profile,progress,per_mille`, one line per point.
pub fn csv(curves: &[Curve]) -> String {
    let mut out = String::from("profile,progress,per_mille\n");
    for c in curves {
        for (p, v) in &c.points {
            out += &format!("{},{p},{v}\n", field(&c.profile));
        }
    }
    out
}

/// `profile,progress,stop,runs`, one line per progress value and stop.
pub fn stops_csv(curves: &[Curve]) -> String {
    let mut out = String::from("profile,progress,stop,runs\n");
    for c in curves {
        for (p, by) in &c.stops {
            for (stop, runs) in by {
                out += &format!("{},{p},{},{runs}\n", field(&c.profile), field(stop));
            }
        }
    }
    out
}
