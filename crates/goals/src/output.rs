//! The output folder of an evaluation or a tune (rules 26 and 27), shared by the command line and the agent: its
//! deterministic name, the check that it does not hold another report, and writing the report with its kept
//! replays, heat maps, curves and `report.md`.

use crate::error::GoalsError;
use crate::heat::HeatMap;
use crate::report::Report;
use crate::runner::GoalRunner;
use crate::{curve, report_md, svg};
use serde_json::Value;
use std::path::{Path, PathBuf};

/// `pong` for `pong.goals.json` (and for `pong.json`).
pub fn stem(path: &Path) -> String {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("goals");
    let name = name.strip_suffix(".json").unwrap_or(name);
    name.strip_suffix(".goals").unwrap_or(name).to_string()
}

/// `<root>/.linterna/goals/<stem>-<digest>`, the digest being the report's last evaluation's (the chosen candidate's
/// held-out evaluation for a tune).
pub fn default_folder(root: &Path, stem: &str, report: &Report) -> PathBuf {
    let digest = report
        .evaluations
        .last()
        .map_or_else(String::new, |r| r.evaluation.digest.to_hex());
    root.join(".linterna/goals")
        .join(format!("{stem}-{digest}"))
}

/// The report without the parts that may differ between two runs of the same work: when it ran, on what code, and
/// the kept replays' paths (which follow from the rest).
fn comparable(v: &Value) -> Value {
    let mut v = v.clone();
    if let Some(o) = v.as_object_mut() {
        for key in ["timing", "provenance", "kept"] {
            o.remove(key);
        }
    }
    v
}

fn io(path: &Path, e: impl std::fmt::Display) -> GoalsError {
    GoalsError::File {
        path: path.display().to_string(),
        reason: e.to_string(),
    }
}

/// Whether `folder` holds a `report.json` that is not `report` outside timing, provenance and kept replays (so
/// writing there would replace another piece of work). A folder without one, or with an unreadable one, holds none.
pub fn holds_other_report(folder: &Path, report: &Report) -> Result<bool, GoalsError> {
    let path = folder.join("report.json");
    if !path.exists() {
        return Ok(false);
    }
    let text = std::fs::read_to_string(&path).map_err(|e| io(&path, e))?;
    let old: Option<Value> = serde_json::from_str(&text).ok();
    let new = serde_json::to_value(report).map_err(|e| GoalsError::Other(e.to_string()))?;
    Ok(old.as_ref().map(comparable) != Some(comparable(&new)))
}

/// Writes the report and everything it points to into `folder`: kept replays, heat maps, curves (for the first
/// progress metric), `report.md` and `report.json` (last, so a folder with one is complete); returns its path.
/// `note` hears what is being done, and that a heat map asking for `over_capture` was written plain.
pub fn write_all(
    report: &mut Report,
    runner: &GoalRunner,
    folder: &Path,
    note: &mut dyn FnMut(String),
) -> Result<PathBuf, GoalsError> {
    std::fs::create_dir_all(folder).map_err(|e| io(folder, e))?;
    note("re-running kept runs with recording".to_string());
    report.keep_replays(runner, folder)?;
    let file = report.provenance.file.clone();
    let records = report
        .evaluations
        .last()
        .map_or(&[][..], |r| &r.evaluation.records[..]);
    for (i, spec) in file.file.report.heat_maps.iter().enumerate() {
        HeatMap::build(spec, i as u16, records)?.write(folder)?;
        if spec.over_capture {
            let name = &spec.name;
            note(format!(
                "heat map {name}: drawing over a capture is not supported yet; wrote the plain map"
            ));
        }
    }
    let curves = curve::curves(&file, records);
    if let Some(metric) = curves.first().map(|c| c.metric.clone()) {
        let series: Vec<(String, Vec<(i64, u32)>)> = curves
            .iter()
            .map(|c| (c.profile.clone(), c.points.clone()))
            .collect();
        let title = format!("Runs reaching each {metric}");
        let chart = svg::line_chart(&title, &metric, "runs reaching it, per mille", &series);
        let files = [
            (format!("curve-{metric}.csv"), curve::csv(&curves)),
            (
                format!("curve-{metric}-stops.csv"),
                curve::stops_csv(&curves),
            ),
            (format!("curve-{metric}.svg"), chart),
        ];
        for (name, text) in files {
            let path = folder.join(name);
            std::fs::write(&path, text).map_err(|e| io(&path, e))?;
        }
    }
    report_md::write_markdown(report, folder)?;
    report.write_json(folder)
}
