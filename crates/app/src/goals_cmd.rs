//! `linterna goals` (design by goals, rule 26): evaluate a goals file, writing the report and its kept replays into
//! an output folder.

use crate::Catalog;
use crate::cli::{EvaluateArgs, GoalsArgs, GoalsCommand};
use anyhow::{Context, anyhow, bail};
use goals::evaluate::evaluate as run_evaluation;
use goals::exec::LocalPool;
use goals::report::{Report, Source, Timing, Tree};
use goals::{Candidate, GoalRunner, GoalsFile, ResolvedFile, report_md};
use serde_json::Value;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// Runs a `goals` command in the current directory, with progress on stderr and results on stdout.
pub fn run(catalog: &Catalog, args: GoalsArgs) -> anyhow::Result<()> {
    let root = std::env::current_dir()?;
    let (mut out, mut err) = (std::io::stdout().lock(), std::io::stderr().lock());
    match args.command {
        GoalsCommand::Evaluate(a) => evaluate(catalog, &a, &root, &mut out, &mut err).map(|_| ()),
    }
}

fn read(path: &Path) -> anyhow::Result<String> {
    std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))
}

/// The goal bot `bot` of `game`, or an error listing the game's bots.
fn runner_for(catalog: &Catalog, game: &str, bot: &str) -> anyhow::Result<GoalRunner> {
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

/// The code a report was made with (rule 20). The game's crate comes from its type path; commits, trees, the
/// `Cargo.lock` hash and the compiler are `"unknown"` here (read from `git` in DG-10a2), which `reproduce` treats
/// like a dirty tree.
pub(crate) fn source(catalog: &Catalog, game: &str, _root: &Path) -> Source {
    let registry = catalog.agent_registry(true);
    let type_path = registry
        .entries
        .iter()
        .find(|e| e.name == game)
        .map_or("unknown", |e| e.type_path);
    let unknown = || "unknown".to_string();
    Source {
        engine_commit: unknown(),
        engine_tree: Tree::Unknown,
        game_crate: type_path
            .split("::")
            .next()
            .unwrap_or("unknown")
            .to_string(),
        game_commit: unknown(),
        game_tree: Tree::Unknown,
        cargo_lock: unknown(),
        rustc: unknown(),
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

/// Writes the report and everything it points to into `folder`: kept replays, `report.md` and `report.json` (last);
/// returns `report.json`'s path.
pub(crate) fn write(
    report: &mut Report,
    runner: &GoalRunner,
    folder: &Path,
    err: &mut dyn Write,
) -> anyhow::Result<PathBuf> {
    std::fs::create_dir_all(folder).with_context(|| format!("creating {}", folder.display()))?;
    writeln!(err, "re-running kept runs with recording")?;
    report.keep_replays(runner, folder)?;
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
    let source = source(catalog, runner.game, root);
    let mut report = Report::evaluation(&file, &runner, source, &e, [0, n], Some(timing))?;
    let folder = folder(root, &stem(&args.file), &report, args.out.as_deref())?;
    let path = write(&mut report, &runner, &folder, err)?;
    writeln!(out, "{}", path.display())?;
    Ok(path)
}
