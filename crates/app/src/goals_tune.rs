//! `linterna goals tune`, `query` and `evaluate --bench` (design by goals, rules 26 and 30).

use crate::Catalog;
use crate::cli::{EvaluateArgs, QueryArgs, TuneArgs};
use crate::goals_cmd::{folder, load, read, report_evaluation, runner_for, source, timing, write};
use anyhow::{Context, bail};
use goals::Candidate;
use goals::evaluate::evaluate as run_evaluation;
use goals::exec::LocalPool;
use goals::output::stem;
use goals::report::Report;
use goals::search_log::SearchLog;
use goals::tune::{Phase, TuneStep};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime};

fn step_line(i: usize, s: &TuneStep) -> String {
    let phase = match s.phase {
        Phase::Base => "base",
        Phase::Sweep => "sweep",
        Phase::Screen => "screen",
        Phase::Confirm => "confirm",
    };
    let loss = s
        .loss
        .map_or_else(|| "refused".to_string(), |l| format!("loss {l}"));
    let cached = if s.cached { ", cached" } else { "" };
    format!(
        "step {i}: {phase} candidate {} on runs {}..{}, {loss}{cached}",
        s.number, s.range[0], s.range[1]
    )
}

/// `linterna goals tune`: tunes the file's parameters (rule 22) and writes a report with its search log, also as
/// `search-log.jsonl`; prints the report's path last. A failed tune keeps its partial log in
/// `.linterna/goals/<stem>-partial/`.
pub fn tune(
    catalog: &Catalog,
    args: &TuneArgs,
    root: &Path,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> anyhow::Result<PathBuf> {
    tune_on(catalog, args, root, None, out, err)
}

/// [`tune`], on the hosts `remote` lists when given (`--remote`).
pub fn tune_on(
    catalog: &Catalog,
    args: &TuneArgs,
    root: &Path,
    remote: Option<&Path>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> anyhow::Result<PathBuf> {
    let (runner, file) = load(catalog, &args.file, &[])?;
    let params = file.file.params.len();
    writeln!(
        err,
        "tuning {params} parameters of {} with bot {}",
        runner.game, runner.bot
    )?;
    let (start, started) = (Instant::now(), SystemTime::now());
    let mut log = SearchLog::default();
    let mut exec = crate::goals_remote_cmd::executor(
        catalog,
        runner.game,
        root,
        remote,
        jobs(args.jobs, &file),
    )?;
    let result = goals::tune::tune(&file, &runner, &mut exec, &mut |s| {
        let _ = writeln!(err, "{}", step_line(log.steps.len(), s));
        log.push(s);
    });
    exec.warn(err)?;
    let result = match result {
        Ok(result) => result,
        Err(e) => {
            let partial = root
                .join(".linterna/goals")
                .join(format!("{}-partial", stem(&args.file)));
            std::fs::create_dir_all(&partial)?;
            let path = partial.join("search-log.jsonl");
            std::fs::write(&path, log.lines()?)?;
            bail!(
                "the tune failed: {e}; its search log so far is in {}",
                path.display()
            );
        }
    };
    log.finish(&result);
    writeln!(
        err,
        "stopped: {:?}, after {} runs",
        result.stop, result.spent
    )?;
    let timing = timing(start, started, result.spent);
    let source = source(catalog, runner.game, root);
    let mut report = Report::tune(&file, &runner, source, &result, &log, Some(timing))?;
    let folder = folder(root, &stem(&args.file), &report, args.out.as_deref())?;
    let path = write(catalog, &mut report, &runner, &folder, err)?;
    std::fs::write(folder.join("search-log.jsonl"), log.lines()?)?;
    writeln!(out, "{}", path.display())?;
    Ok(path)
}

/// `linterna goals query`: runs `condition` over the report's kept replays and prints, per replay, one JSON line with
/// the first tick it holds (or null) and how many ticks it holds.
pub fn query(
    catalog: &Catalog,
    args: &QueryArgs,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> anyhow::Result<()> {
    let report = Report::from_json(&read(&args.report)?)
        .with_context(|| format!("reading {}", args.report.display()))?;
    let runner = runner_for(catalog, &report.game, &report.bot)?;
    let folder = args.report.parent().unwrap_or(Path::new("."));
    let kept: Vec<_> = report
        .kept
        .iter()
        .filter_map(|k| k.path.as_ref().map(|p| (k, p)))
        .collect();
    if kept.is_empty() {
        writeln!(err, "the report keeps no replays")?;
    }
    for (k, path) in kept {
        // Only a plain relative path stays inside the folder, whatever an edited report says.
        let plain = Path::new(path)
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)));
        if !plain {
            bail!("kept replay {path} is not inside the report's folder");
        }
        let (first, count) = (runner.query)(&folder.join(path), &args.condition)?;
        let line = serde_json::json!({
            "replay": path, "profile": k.profile, "run": k.run, "reasons": k.reasons,
            "first_tick": first, "count": count,
        });
        writeln!(out, "{line}")?;
    }
    Ok(())
}

/// `linterna goals evaluate --bench`: the evaluation timed on one job and then on `--jobs`, printing runs and ticks
/// per second and the parallel efficiency (rule 30) before writing the report as `evaluate` does.
pub fn bench(
    catalog: &Catalog,
    args: &EvaluateArgs,
    root: &Path,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> anyhow::Result<PathBuf> {
    let (runner, file) = load(catalog, &args.file, &args.set)?;
    let n = args.runs.unwrap_or(file.file.budget.runs_per_eval);
    let candidate = Candidate::base(file.file.params.len());
    let jobs = LocalPool::new(jobs(args.jobs, &file)).jobs;
    let timed = |jobs: u32| -> anyhow::Result<_> {
        let start = Instant::now();
        let e = run_evaluation(&file, &runner, &mut LocalPool { jobs }, &candidate, 0..n)?;
        Ok((start.elapsed().as_micros().max(1), e))
    };
    writeln!(err, "bench: {n} runs per profile on one job")?;
    let (one, _) = timed(1)?;
    writeln!(err, "bench: the same on {jobs} jobs")?;
    let started = SystemTime::now();
    let (many, e) = timed(jobs)?;
    let runs = e.records.len() as u128;
    let ticks: u128 = e.records.iter().map(|r| u128::from(r.ticks)).sum();
    let per_second = |count: u128, micros: u128| count * 1_000_000 / micros;
    writeln!(
        out,
        "runs per second: {} on one job, {} on {jobs} jobs",
        per_second(runs, one),
        per_second(runs, many)
    )?;
    writeln!(
        out,
        "ticks per second: {} on one job, {} on {jobs} jobs",
        per_second(ticks, one),
        per_second(ticks, many)
    )?;
    writeln!(
        out,
        "parallel efficiency: {} percent on {jobs} jobs",
        one * 100 / (many * u128::from(jobs))
    )?;
    let timing = goals::report::Timing {
        started: timing(Instant::now(), started, 0).started,
        seconds: (many / 1_000_000) as u64,
        runs_per_second: per_second(runs, many) as u64,
    };
    report_evaluation(catalog, args, root, (&runner, &file), &e, timing, out, err)
}

/// `--jobs`, else the file's `budget.jobs` (rule 17); `None` leaves the default.
pub(crate) fn jobs(flag: Option<u32>, file: &goals::ResolvedFile) -> Option<u32> {
    flag.or(file.file.budget.jobs.map(goals::exec::cap_jobs))
}
