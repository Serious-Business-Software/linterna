//! `linterna goals` (design by goals, rule 26): evaluate a goals file and reproduce a report, writing the report, its
//! kept replays, heat maps and difficulty curves into an output folder.

use crate::Catalog;
use crate::cli::{EvaluateArgs, GoalsArgs, GoalsCommand, ReproduceArgs};
use anyhow::{Context, anyhow, bail};
use game::StateHasher;
use goals::evaluate::{Evaluation, evaluate as run_evaluation};
use goals::exec::LocalPool;
use goals::heat::HeatMap;
use goals::report::{Report, Source, Timing, Tree};
use goals::{Candidate, GoalRunner, GoalsFile, ResolvedFile, curve, report_md, svg};
use serde_json::Value;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// Runs a `goals` command in the current directory, with progress on stderr and results on stdout.
pub fn run(catalog: &Catalog, args: GoalsArgs) -> anyhow::Result<()> {
    let root = std::env::current_dir()?;
    let (mut out, mut err) = (std::io::stdout().lock(), std::io::stderr().lock());
    match args.command {
        GoalsCommand::Evaluate(a) if args.bench => {
            crate::goals_tune::bench(catalog, &a, &root, &mut out, &mut err).map(|_| ())
        }
        _ if args.bench => bail!("--bench goes with goals evaluate"),
        GoalsCommand::Evaluate(a) => evaluate(catalog, &a, &root, &mut out, &mut err).map(|_| ()),
        GoalsCommand::Tune(a) => {
            crate::goals_tune::tune(catalog, &a, &root, &mut out, &mut err).map(|_| ())
        }
        GoalsCommand::Query(a) => crate::goals_tune::query(catalog, &a, &mut out, &mut err),
        GoalsCommand::Reproduce(a) => reproduce(catalog, &a, &mut out, &mut err),
    }
}

pub(crate) fn read(path: &Path) -> anyhow::Result<String> {
    std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))
}

/// The goal bot `bot` of `game`, or an error listing the game's bots.
pub(crate) fn runner_for(catalog: &Catalog, game: &str, bot: &str) -> anyhow::Result<GoalRunner> {
    if let Some(runner) = catalog.goal_runner(game, bot) {
        return Ok(runner);
    }
    if catalog.default_config(game).is_none() {
        bail!(
            "unknown game {game:?}; valid games: {}",
            catalog.names().join(", ")
        );
    }
    let bots: Vec<&str> = catalog.goal_runners(game).iter().map(|r| r.bot).collect();
    bail!(
        "game {game:?} has no bot {bot:?}; its bots: {}",
        if bots.is_empty() {
            "none".to_string()
        } else {
            bots.join(", ")
        }
    )
}

/// Reads and resolves a goals file, with `sets` (`POINTER=JSON`) applied to its base config.
pub(crate) fn load(
    catalog: &Catalog,
    path: &Path,
    sets: &[String],
) -> anyhow::Result<(GoalRunner, ResolvedFile)> {
    let mut file: GoalsFile = serde_json::from_str(&read(path)?)
        .with_context(|| format!("reading {}", path.display()))?;
    let bot = file
        .players
        .first()
        .map(|p| p.bot.clone())
        .unwrap_or_default();
    let runner = runner_for(catalog, &file.game, &bot)?;
    let default: Value =
        serde_json::from_str(catalog.default_config(&file.game).unwrap_or("null"))?;
    if !sets.is_empty() {
        let mut config = file.config.take().unwrap_or_else(|| default.clone());
        game::overrides::apply_overrides(&mut config, sets).map_err(|e| anyhow!("--set: {e}"))?;
        file.config = Some(config);
    }
    runner
        .load(&file, &default)
        .map_err(|errors| {
            let lines: Vec<String> = errors.iter().map(|e| format!("  {e}")).collect();
            anyhow!("{} has problems:\n{}", path.display(), lines.join("\n"))
        })
        .map(|resolved| (runner, resolved))
}

fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn tree(dir: &Path) -> Tree {
    match git(dir, &["status", "--porcelain"]) {
        Some(s) if s.is_empty() => Tree::Clean,
        Some(_) => Tree::Dirty,
        None => Tree::Unknown,
    }
}

/// The code a report was made with (rule 20): the engine checkout this binary was built from, and the game's checkout,
/// taken to be `root`; `"unknown"` where `git` or a checkout is unavailable.
pub(crate) fn source(catalog: &Catalog, game: &str, root: &Path) -> Source {
    let engine = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let registry = catalog.agent_registry(true);
    let type_path = registry
        .entries
        .iter()
        .find(|e| e.name == game)
        .map_or("unknown", |e| e.type_path);
    let lock = std::fs::read(engine.join("Cargo.lock")).ok().map(|bytes| {
        let mut h = StateHasher::new();
        bytes.iter().for_each(|b| h.write_u32(u32::from(*b)));
        h.finish().to_hex()
    });
    let rustc = Command::new("rustc")
        .arg("--version")
        .output()
        .ok()
        .filter(|o| o.status.success());
    let unknown = || "unknown".to_string();
    Source {
        engine_commit: git(&engine, &["rev-parse", "HEAD"]).unwrap_or_else(unknown),
        engine_tree: tree(&engine),
        game_crate: type_path
            .split("::")
            .next()
            .unwrap_or("unknown")
            .to_string(),
        game_commit: git(root, &["rev-parse", "HEAD"]).unwrap_or_else(unknown),
        game_tree: tree(root),
        cargo_lock: lock.unwrap_or_else(unknown),
        rustc: rustc.map_or_else(unknown, |o| {
            String::from_utf8_lossy(&o.stdout).trim().to_string()
        }),
    }
}

pub(crate) fn timing(start: Instant, started: SystemTime, runs: u64) -> Timing {
    let millis = start.elapsed().as_millis().max(1) as u64;
    let since = started
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    Timing {
        started: format!("unix:{since}"),
        seconds: millis / 1000,
        runs_per_second: runs * 1000 / millis,
    }
}

/// `pong` for `pong.goals.json`.
pub(crate) fn stem(path: &Path) -> String {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("goals");
    let name = name.strip_suffix(".json").unwrap_or(name);
    name.strip_suffix(".goals").unwrap_or(name).to_string()
}

fn comparable(v: &Value) -> Value {
    let mut v = v.clone();
    if let Some(o) = v.as_object_mut() {
        for key in ["timing", "provenance", "kept"] {
            o.remove(key);
        }
    }
    v
}

/// The output folder: `out`, or `<root>/.linterna/goals/<stem>-<digest>/`, which may be overwritten only by the same
/// report (differing under `timing` and `provenance` at most).
pub(crate) fn folder(
    root: &Path,
    stem: &str,
    report: &Report,
    out: Option<&Path>,
) -> anyhow::Result<PathBuf> {
    if let Some(out) = out {
        return Ok(out.to_path_buf());
    }
    let digest = report
        .evaluations
        .last()
        .map_or_else(String::new, |r| r.evaluation.digest.to_hex());
    let folder = root
        .join(".linterna/goals")
        .join(format!("{stem}-{digest}"));
    let existing = folder.join("report.json");
    if existing.exists() {
        let old: Option<Value> = serde_json::from_str(&read(&existing)?).ok();
        if old.as_ref().map(comparable) != Some(comparable(&serde_json::to_value(report)?)) {
            bail!(
                "{} holds a different report; pass --out {} to overwrite it",
                folder.display(),
                folder.display()
            );
        }
    }
    Ok(folder)
}

/// Writes the report and everything it points to into `folder`: kept replays, heat maps, curves, `report.md` and
/// `report.json` (last); returns `report.json`'s path.
pub(crate) fn write(
    report: &mut Report,
    runner: &GoalRunner,
    folder: &Path,
    err: &mut dyn Write,
) -> anyhow::Result<PathBuf> {
    std::fs::create_dir_all(folder).with_context(|| format!("creating {}", folder.display()))?;
    writeln!(err, "re-running kept runs with recording")?;
    report.keep_replays(runner, folder)?;
    let file = report.provenance.file.clone();
    let records = report
        .evaluations
        .last()
        .map_or(&[][..], |r| &r.evaluation.records[..]);
    for (i, spec) in file.file.report.heat_maps.iter().enumerate() {
        HeatMap::build(spec, i as u16, records)?.write(folder)?;
        if spec.over_capture {
            writeln!(
                err,
                "heat map {}: drawing over a capture is not supported yet; wrote the plain map",
                spec.name
            )?;
        }
    }
    let curves = curve::curves(&file, records);
    if let Some(metric) = curves.first().map(|c| c.metric.clone()) {
        let series: Vec<(String, Vec<(i64, u32)>)> = curves
            .iter()
            .map(|c| (c.profile.clone(), c.points.clone()))
            .collect();
        let chart = svg::line_chart(
            &format!("Runs reaching each {metric}"),
            &metric,
            "runs reaching it, per mille",
            &series,
        );
        std::fs::write(
            folder.join(format!("curve-{metric}.csv")),
            curve::csv(&curves),
        )?;
        std::fs::write(
            folder.join(format!("curve-{metric}-stops.csv")),
            curve::stops_csv(&curves),
        )?;
        std::fs::write(folder.join(format!("curve-{metric}.svg")), chart)?;
    }
    report_md::write_markdown(report, folder)?;
    Ok(report.write_json(folder)?)
}

/// `linterna goals evaluate`: evaluates the base config (with `--set` overrides) and writes a report; prints the
/// report's path as stdout's last line and returns it.
pub fn evaluate(
    catalog: &Catalog,
    args: &EvaluateArgs,
    root: &Path,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> anyhow::Result<PathBuf> {
    let (runner, file) = load(catalog, &args.file, &args.set)?;
    let n = args.runs.unwrap_or(file.file.budget.runs_per_eval);
    let profiles = file.run_profiles.len();
    writeln!(
        err,
        "evaluating {n} runs of {profiles} profiles of {} with bot {}",
        runner.game, runner.bot
    )?;
    let (start, started) = (Instant::now(), SystemTime::now());
    let candidate = Candidate::base(file.file.params.len());
    let e = run_evaluation(
        &file,
        &runner,
        &mut LocalPool::new(args.jobs),
        &candidate,
        0..n,
    )?;
    let timing = timing(start, started, e.records.len() as u64);
    report_evaluation(catalog, args, root, (&runner, &file), &e, timing, out, err)
}

/// Writes the report of evaluation `e` on runs `0..n` and prints its path last.
#[allow(clippy::too_many_arguments)]
pub(crate) fn report_evaluation(
    catalog: &Catalog,
    args: &EvaluateArgs,
    root: &Path,
    (runner, file): (&GoalRunner, &ResolvedFile),
    e: &Evaluation,
    timing: Timing,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> anyhow::Result<PathBuf> {
    let n = e.records.iter().map(|r| r.run + 1).max().unwrap_or(0);
    let source = source(catalog, runner.game, root);
    let mut report = Report::evaluation(file, runner, source, e, [0, n], Some(timing))?;
    let folder = folder(root, &stem(&args.file), &report, args.out.as_deref())?;
    let path = write(&mut report, runner, &folder, err)?;
    writeln!(out, "{}", path.display())?;
    Ok(path)
}

/// `linterna goals reproduce`: re-runs a report's evaluations and checks their records and digests (rule 20).
pub fn reproduce(
    catalog: &Catalog,
    args: &ReproduceArgs,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> anyhow::Result<()> {
    let report = Report::from_json(&read(&args.report)?)
        .with_context(|| format!("reading {}", args.report.display()))?;
    let runner = runner_for(catalog, &report.game, &report.bot)?;
    let n = report.evaluations.len();
    writeln!(err, "re-running {n} evaluations")?;
    let found = goals::reproduce::reproduce(&report, &runner, &mut LocalPool::new(args.jobs))?;
    for w in &found.warnings {
        writeln!(err, "warning: {w}")?;
    }
    if let Some(m) = found.mismatch {
        let profiles: Vec<&String> = report.provenance.file.file.profiles.keys().collect();
        let profile = profiles
            .get(usize::from(m.profile))
            .map_or("?", |p| p.as_str());
        bail!(
            "evaluation {} does not reproduce: run {} of profile {profile} differs from the report",
            m.evaluation,
            m.run
        );
    }
    writeln!(
        out,
        "reproduced: {n} evaluations match their records and digests"
    )?;
    Ok(())
}
