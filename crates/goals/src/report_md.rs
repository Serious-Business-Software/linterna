//! `report.md`: the report for people. Times are shown in seconds with three decimals by integer division (rule 12).

use crate::error::GoalsError;
use crate::file::{Target, Unit};
use crate::report::{Report, Tree};
use crate::stats::{Bound, Estimate};
use crate::status::GoalResult;
use crate::tune::{Phase, StopReason};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// `ticks` at `rate` ticks a second as seconds with three decimals, rounded toward zero.
pub fn seconds(ticks: i64, rate: u32) -> String {
    let millis = i128::from(ticks) * 1000 / i128::from(rate.max(1));
    let sign = if millis < 0 { "-" } else { "" };
    format!("{sign}{}.{:03}", millis.abs() / 1000, millis.abs() % 1000)
}

fn value(v: i64, unit: Unit, rate: u32) -> String {
    match unit {
        Unit::Seconds => format!("{} s", seconds(v, rate)),
        Unit::PerMille => format!("{v} per mille"),
        Unit::Ticks => format!("{v} ticks"),
        Unit::Count | Unit::Raw => v.to_string(),
    }
}

fn target(t: &Target, unit: Unit, rate: u32) -> String {
    match *t {
        Target::Between(lo, hi) => {
            let lo = value(lo, unit, rate);
            format!(
                "{} to {}",
                lo.split(' ').next().unwrap_or(&lo),
                value(hi, unit, rate)
            )
        }
        Target::AtMost(x) => format!("at most {}", value(x, unit, rate)),
        Target::AtLeast(x) => format!("at least {}", value(x, unit, rate)),
    }
}

fn result(r: &GoalResult, unit: Unit, rate: u32) -> String {
    // The unit is shown once, after the estimate.
    let bare = |v: i64| match unit {
        Unit::Seconds => seconds(v, rate),
        _ => v.to_string(),
    };
    let bound = |b: Bound| match b {
        Bound::Open => "open".to_string(),
        Bound::At(v) => bare(v),
        Bound::NotReached => "not reached".to_string(),
    };
    let estimate = match r.estimate {
        Estimate::At(v) => value(v, unit, rate),
        Estimate::NotReached => "not reached".to_string(),
        Estimate::NoData => return "no data".to_string(),
    };
    format!(
        "{estimate} ({} to {})",
        bound(r.interval[0]),
        bound(r.interval[1])
    )
}

/// The report as Markdown. A report made from a dirty or unknown tree says so on its first line.
pub fn markdown(report: &Report) -> String {
    let mut md = String::new();
    let source = &report.provenance.source;
    if source.engine_tree != Tree::Clean || source.game_tree != Tree::Clean {
        md += "> Made from a dirty or unknown working tree: `reproduce` cannot check the code.\n\n";
    }
    let file = &report.provenance.file;
    let rate = file.tick_rate;
    let _ = writeln!(
        md,
        "# Goals report: {} (bot `{}`)\n",
        report.game, report.bot
    );
    let values: Vec<String> = report
        .values
        .iter()
        .map(|(p, v)| format!("`{p}` = {v}"))
        .collect();
    match values.is_empty() {
        true => md += "Config: the base config.\n",
        false => {
            let _ = writeln!(md, "Config: {}.", values.join(", "));
        }
    }
    if let (Some(stop), Some([spent, max])) = (report.stop, report.spent) {
        let why = match stop {
            StopReason::AllMet => "every goal was met",
            StopReason::Converged => "the search converged",
            StopReason::Budget => "the run budget ran out",
        };
        let _ = writeln!(md, "Stopped: {why}, after {spent} of {max} runs.");
    }
    let tune = report.stop.is_some();
    md += "\n| Goal | Profile | Target |";
    md += if tune {
        " Before | After | Status |\n|---|---|---|---|---|---|\n"
    } else {
        " Result | Status |\n|---|---|---|---|---|\n"
    };
    for g in &report.goals {
        let _ = write!(
            md,
            "| {} | {} | {} |",
            g.name,
            g.profile,
            target(&g.target, g.unit, rate)
        );
        if tune {
            let before = g
                .before
                .as_ref()
                .map_or("".into(), |b| result(b, g.unit, rate));
            let _ = write!(md, " {before} |");
        }
        let _ = writeln!(
            md,
            " {} | {:?} |",
            result(&g.after, g.unit, rate),
            g.after.status
        );
    }
    if let Some(r) = report.evaluations.first() {
        let [a, b] = r.runs;
        let _ = write!(
            md,
            "\nResults are from runs {a} to {} of each profile; intervals are approximately 95 percent.",
            b - 1
        );
    }
    if tune {
        md += " These are held-out runs, which the search never used. They are fixed by the file's seed, so if you tune the same file repeatedly, change `seed` to keep them honest.";
    }
    md += "\n";
    if !report.warnings.is_empty() {
        md += "\n## Warnings\n\n";
        for w in &report.warnings {
            let _ = writeln!(md, "- {w}");
        }
    }
    if !report.search_log.is_empty() {
        let log = &report.search_log;
        let cached = log.iter().filter(|s| s.cached).count();
        let runs: u64 = log.iter().map(|s| s.cost).sum();
        let _ = writeln!(
            md,
            "\n## Search log\n\n{} evaluations ({cached} from the cache), {runs} runs.\n",
            log.len()
        );
        md += "| # | Candidate | Phase | Runs | Loss | Cached |\n|---|---|---|---|---|---|\n";
        for s in log {
            let phase = match s.phase {
                Phase::Base => "base",
                Phase::Sweep => "sweep",
                Phase::Screen => "screen",
                Phase::Confirm => "confirm",
            };
            let loss = s.loss.map_or("refused".to_string(), |l| l.to_string());
            let positions: Vec<String> = s
                .candidate
                .positions
                .iter()
                .map(|p| p.map_or("base".into(), |p| p.to_string()))
                .collect();
            let _ = writeln!(
                md,
                "| {} | {} | {phase} | {}..{} | {loss} | {} |",
                s.number,
                positions.join(", "),
                s.range[0],
                s.range[1],
                if s.cached { "yes" } else { "" }
            );
        }
    }
    md
}

/// Writes `report.md` into `dir` and returns its path.
pub fn write_markdown(report: &Report, dir: &Path) -> Result<PathBuf, GoalsError> {
    let path = dir.join("report.md");
    std::fs::write(&path, markdown(report)).map_err(|e| GoalsError::File {
        path: path.display().to_string(),
        reason: e.to_string(),
    })?;
    Ok(path)
}
