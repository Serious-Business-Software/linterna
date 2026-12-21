pub mod assertions;
pub mod checks;
pub mod dep_cache;
pub mod disk;
pub mod env;
pub mod features;
pub mod git;
pub mod gogate;
pub mod limit;
pub mod parallel;
pub mod remote;
pub mod report;

use anyhow::{Context, Result};
use report::{Report, Status, Tier};
use serde::Deserialize;
use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};

#[derive(clap::Args, Debug)]
pub struct GateArgs {
    /// Commit to compare against (default: the candidate's first parent).
    #[arg(long)]
    pub parent: Option<String>,
    /// Commit to check.
    #[arg(long, default_value = "HEAD")]
    pub candidate: String,
    /// Run the full tier.
    #[arg(long)]
    pub full: bool,
    /// Why this step has no new test (recorded in the report).
    #[arg(long)]
    pub no_test_reason: Option<String>,
    /// Reviewer override: this commit only adds tests for existing behavior, so they pass on the parent too (recorded).
    #[arg(long)]
    pub coverage_only: Option<String>,
    /// Reviewer override: this commit keeps behavior, so every added or changed test passes on the parent too
    /// (recorded).
    #[arg(long)]
    pub refactor: Option<String>,
    /// Reviewer override: turn protected-file violations on this path into a recorded pass (repeatable).
    #[arg(long)]
    pub allow_protected_edits: Vec<String>,
    /// Accept this new crate (only at `crates/<name>/Cargo.toml`); repeat for several.
    #[arg(long)]
    pub allow_new_member: Vec<String>,
    /// Reviewer override: this parent test may fail in the answer-key run (repeatable); it must exist and fail.
    #[arg(long)]
    pub allow_answer_key_failure: Vec<String>,
    /// Reviewer override: let a step over the size limits pass, with the reason recorded (for a squashed lane).
    #[arg(long)]
    pub allow_large_step: Option<String>,
    /// Reviewer override: accept a `--parent` that is not the candidate's first parent (recorded in the report).
    #[arg(long)]
    pub allow_foreign_parent: bool,
    /// Reviewer override: accept new scorecard baselines.
    #[arg(long)]
    pub rebaseline: bool,
    /// Seconds one run of a new test file on the parent may take before red_green kills it and fails (default 300).
    #[arg(long)]
    pub parent_run_limit: Option<u64>,
    /// Debugging only: leave old gate worktrees in place instead of pruning them after the run.
    #[arg(long)]
    pub keep_worktrees: bool,
    /// Run the gate remotely via gogate on Hetzner (the default when `xtask/gate.toml` sets `ENGINE_GATE_REMOTE = "gogate"`).
    #[arg(long)]
    pub remote: bool,
    /// Run the gate on this machine even when `xtask/gate.toml` selects a remote server (recorded in the report).
    #[arg(long)]
    pub local: bool,
    /// Also write the rows and timings as JSON here (used by the remote gate's container).
    #[arg(long, hide = true)]
    pub emit_json: Option<PathBuf>,
    /// Write the report into this directory instead of `target/gate` (the remote container's root-only directory).
    #[arg(long, hide = true)]
    pub report_dir: Option<PathBuf>,
}

#[derive(Deserialize)]
struct Registry {
    checks: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    id: String,
    active: bool,
}

/// The lock file for one main repository: FNV-1a over its path (stable across runs), so a gate on another
/// repository, such as a test's temporary one, never waits for this one.
pub fn lock_path(home: &Path, main_root: &Path) -> PathBuf {
    let hash = main_root
        .as_os_str()
        .as_encoded_bytes()
        .iter()
        .fold(0xcbf29ce484222325u64, |h, &b| {
            (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
        });
    home.join(format!(".engine-gate-{:012x}.lock", hash >> 16))
}

fn lock(main_root: &Path) -> Result<File> {
    let home = std::env::var_os("HOME").context("HOME is not set")?;
    let file = File::create(lock_path(Path::new(&home), main_root))?;
    match file.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => {
            println!("another gate is running for this repository; waiting for its lock");
            file.lock()?;
        }
        Err(TryLockError::Error(e)) => return Err(e.into()),
    }
    Ok(file)
}

/// `xtask/gate.toml` of this gate's own source, or `None` when it does not exist.
fn config_text() -> Result<Option<String>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("gate.toml");
    match std::fs::read_to_string(&path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("reading {}", path.display())),
    }
}

type StageRow = (String, Status, String, f64);

/// The reviewer lists each check takes, built once so the sequential gate and the parallel stage pass the same ones:
/// red_green treats `--allow-protected-edits` test files as authorized edits, and the answer key allows
/// `--allow-answer-key-failure` tests and keeps the candidate's `--allow-protected-edits` test files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckLists {
    pub red_green_allowed: Vec<String>,
    pub answer_failures: Vec<String>,
    pub answer_kept: Vec<String>,
    /// How long red_green lets one run of a new test file take on the parent (GG-1).
    pub parent_run_limit: std::time::Duration,
}

pub fn check_lists(args: &GateArgs) -> CheckLists {
    CheckLists {
        red_green_allowed: args.allow_protected_edits.clone(),
        answer_failures: args.allow_answer_key_failure.clone(),
        answer_kept: args.allow_protected_edits.clone(),
        parent_run_limit: args.parent_run_limit.map_or(
            limit::DEFAULT_PARENT_RUN_LIMIT,
            std::time::Duration::from_secs,
        ),
    }
}

fn take_row(rows: &mut Vec<StageRow>, id: &str) -> Option<StageRow> {
    let at = rows.iter().position(|r| r.0 == id)?;
    Some(rows.remove(at))
}

fn report_rows(report: Report) -> Vec<StageRow> {
    let mut found = Vec::new();
    for ((id, status, detail), (_, seconds)) in report.rows.into_iter().zip(report.timings) {
        found.push((id, status, detail, seconds));
    }
    found
}

/// Runs `static`, `red_green` and `tests` (with `answer_key`) at once, each in its own seeded target. The `tests`
/// job keeps its own order: the suite first, then the answer key in the same target after `cargo clean --workspace`.
fn run_stage(
    repo: &Path,
    parent: &str,
    candidate: &str,
    flags: &checks::red_green::RedFlags,
    lists: &CheckLists,
) -> Vec<StageRow> {
    let (repo_static, candidate_static) = (repo.to_path_buf(), candidate.to_string());
    let cw = git::worktree(repo, candidate).unwrap_or_else(|_| repo.join("target/missing"));
    let static_target = parallel::target(&cw, "static");
    let static_job: Box<dyn FnOnce() -> Vec<StageRow> + Send> = Box::new(move || {
        let mut local = Report::default();
        local.start_clock();
        checks::static_checks::check_with_target(
            &mut local,
            &repo_static,
            &candidate_static,
            Some(&static_target),
        );
        report_rows(local)
    });
    let (repo_red, parent_red, candidate_red) = (
        repo.to_path_buf(),
        parent.to_string(),
        candidate.to_string(),
    );
    let (flags, allowed_red) = (flags.clone(), lists.red_green_allowed.clone());
    let red_limit = lists.parent_run_limit;
    let red_job: Box<dyn FnOnce() -> Vec<StageRow> + Send> = Box::new(move || {
        let mut local = Report::default();
        local.start_clock();
        checks::red_green::check_flags_limited(
            &mut local,
            &repo_red,
            (&parent_red, &candidate_red),
            &flags,
            &allowed_red,
            Some("red_green"),
            red_limit,
        );
        report_rows(local)
    });
    let (repo_tests, parent_tests, candidate_tests) = (
        repo.to_path_buf(),
        parent.to_string(),
        candidate.to_string(),
    );
    let (allowed, kept) = (lists.answer_failures.clone(), lists.answer_kept.clone());
    let tests_job: Box<dyn FnOnce() -> Vec<StageRow> + Send> = Box::new(move || {
        let mut local = Report::default();
        local.start_clock();
        checks::tests::check(
            &mut local,
            &repo_tests,
            (&parent_tests, &candidate_tests),
            &allowed,
            &kept,
        );
        report_rows(local)
    });
    let workers = parallel::run_jobs(vec![static_job, red_job, tests_job]);
    let ids: [&[&str]; 3] = [&["static"], &["red_green"], &["tests", "answer_key"]];
    let mut rows = Vec::new();
    for (wanted, result) in ids.iter().zip(workers) {
        match result {
            Ok(mut got) => rows.append(&mut got),
            Err(e) => {
                for id in *wanted {
                    rows.push((id.to_string(), Status::Fail, e.clone(), 0.0));
                }
            }
        }
    }
    rows
}

pub fn run(args: &GateArgs) -> Result<bool> {
    env::child_identity_from_env().map_err(anyhow::Error::msg)?;
    env::held_identity_from_env().map_err(anyhow::Error::msg)?;
    let config = config_text()?;
    let backend = remote::resolve_backend(args.remote, args.local, config.as_deref())
        .map_err(anyhow::Error::msg)?;
    let mode =
        remote::mode(args.remote, args.local, config.as_deref()).map_err(anyhow::Error::msg)?;
    // A remote gate builds nothing here: no lock, no disk guard (which could prune another gate's worktrees without
    // the lock) and no gate worktrees. Modal is disabled; remote runs go through gogate on Hetzner.
    let shipped = backend == remote::Backend::Gogate;
    let repo = PathBuf::from(git::git(Path::new("."), &["rev-parse", "--show-toplevel"])?.trim());
    let main = git::main_root(&repo)?;
    let waited = std::time::Instant::now();
    let _lock = if shipped { None } else { Some(lock(&main)?) };
    let waited = waited.elapsed().as_secs_f64();
    if !shipped {
        disk::guard_free_disk(&main)?;
    }
    let home = std::env::var_os("CARGO_HOME").map(PathBuf::from);
    let home = home
        .unwrap_or_else(|| Path::new(&std::env::var_os("HOME").unwrap_or_default()).join(".cargo"));
    let resolved = git::resolve(&repo, &args.candidate);
    let want = args
        .parent
        .clone()
        .or(resolved.as_ref().ok().map(|c| format!("{c}^")));
    let environment = env::check_environment(&main, &home, want.as_deref().unwrap_or("HEAD"));
    let mut used = Vec::new();
    let mut report = Report::default();
    report.start_clock();
    report.note_time("lock wait (not in total)", waited);
    let tier = if args.full { Tier::Full } else { Tier::Step };
    let cache = match dep_cache::from_env(env::child_identity_from_env().ok().flatten()) {
        Ok(cache) => cache,
        Err(e) => {
            println!("dependency cache refused, building from scratch: {e}");
            None
        }
    };
    let mut names = ("unresolved".to_string(), String::new());
    let (mut parent_error, mut relation) = (None, None);
    if let Err(e) = &environment {
        parent_error = Some(format!("{e:#}"));
    }
    if let (Ok(candidate), Ok(_)) = (&resolved, &environment) {
        let parent = args.parent.clone().unwrap_or(format!("{candidate}^"));
        names.0 = candidate.clone();
        let parent = git::resolve(&repo, &parent)
            .map_err(|e| format!("parent {parent} did not resolve: {e:#}"))
            .and_then(|p| {
                git::parent_relation(&repo, &p, candidate, args.allow_foreign_parent)
                    .map(|note| (p, note))
            });
        match parent {
            Ok((parent, note)) => {
                // Each gets its own detached checkout (and so its own CARGO_TARGET_DIR at `<worktree>/target`), made once.
                if !shipped {
                    used.push(git::worktree(&repo, &parent)?);
                    used.push(git::worktree(&repo, candidate)?);
                }
                (names.1, relation) = (parent, Some(note));
            }
            Err(e) => parent_error = Some(e),
        }
    }
    let how = remote::mode_note(mode);
    match &environment {
        Ok(note) => report.add("env", Status::Pass, &format!("{note}; {how}")),
        Err(e) => report.add("env", Status::Fail, &format!("{e:#}; {how}")),
    }
    match (&relation, &parent_error) {
        (Some(note), _) => report.add("parent", Status::Pass, note),
        (None, Some(e)) => report.add("parent", Status::Fail, e),
        (None, None) => report.add("parent", Status::Fail, "candidate did not resolve"),
    }
    let ready = resolved.is_ok() && parent_error.is_none();
    let (candidate, parent) = &names;
    let registry: Registry = serde_json::from_str(include_str!("../../registry.json"))?;
    let listed: Vec<(String, bool)> = registry
        .checks
        .iter()
        .map(|e| (e.id.clone(), e.active))
        .collect();
    // With a cache the parallel stage needs a seeded target per job, so decide it before seeding and only count it
    // once every seed succeeded. A candidate lock that differs from the judge's falls back to the sequential full
    // build. Without a cache the stage runs on a gate server only (`parallel::staged`).
    let wanted_stage = parallel::stage(cache.is_some(), &listed);
    let mut cache_seeded = false;
    if ready
        && let Some(cache) = &cache
        && let (Ok(pw), Ok(cw)) = (
            git::worktree(&repo, parent),
            git::worktree(&repo, candidate),
        )
    {
        let lock = std::fs::read_to_string(cw.join("Cargo.lock")).unwrap_or_default();
        if cache.matches_lock(&lock) {
            let child = env::child_identity_from_env().ok().flatten();
            cache_seeded = true;
            for target in dep_cache::targets(&pw, &cw, wanted_stage) {
                if let Err(e) = cache.seed(&target, child) {
                    println!("dependency cache seed failed, building from scratch: {e}");
                    cache_seeded = false;
                    break;
                }
            }
        } else {
            println!("candidate Cargo.lock differs from the judge's; building from scratch");
        }
    }
    let staged_stage = parallel::staged(
        cache.is_some(),
        cache_seeded,
        parallel::on_gate_server(),
        &listed,
    );
    if shipped && ready {
        checks::clean::check(&mut report, &repo, &args.candidate);
        match report.failed() {
            true => {
                let why = "not shipped: a local identity check failed".to_string();
                remote::merge(&mut report, Err(why), Ok(Vec::new()), &listed);
            }
            false => gogate::ship(&mut report, &repo, args, (parent, candidate), &listed),
        }
    }
    // The parent's and candidate's trees, re-read after every check: candidate code must not change them.
    let pinned = ready
        .then(|| git::trees(&repo, &[parent, candidate]).ok())
        .flatten();
    let changed = |report: &mut Report, id: &str| {
        if ready && git::trees(&repo, &[parent, candidate]).ok() != pinned {
            report.add(
                id,
                Status::Fail,
                "the parent's or candidate's tree changed during the gate",
            );
        }
    };
    let red_flags = checks::red_green::RedFlags {
        no_test_reason: args.no_test_reason.clone(),
        coverage_only: args.coverage_only.clone(),
        refactor: args.refactor.clone(),
    };
    let lists = check_lists(args);
    let mut staged: Option<Vec<StageRow>> = None;
    for Entry { id, active } in registry.checks.iter().filter(|_| !(shipped && ready)) {
        env::reap_children();
        changed(&mut report, "repository");
        if staged_stage && parallel::STAGE.contains(&id.as_str()) && staged.is_none() {
            staged = Some(run_stage(&repo, parent, candidate, &red_flags, &lists));
        }
        if staged_stage && parallel::STAGE.contains(&id.as_str()) {
            let rows = staged
                .as_mut()
                .expect("the stage runs before its first row");
            let ids: &[&str] = match id.as_str() {
                "tests" => &["tests", "answer_key"],
                other => &[other],
            };
            for name in ids {
                let (status, detail, seconds) = match take_row(rows, name) {
                    Some((_, status, detail, seconds)) => (status, detail, seconds),
                    None => (
                        Status::Fail,
                        "the parallel stage produced no row".to_string(),
                        0.0,
                    ),
                };
                report.add_timed(name, status, &detail, seconds);
            }
            continue;
        }
        match (id.as_str(), *active, ready) {
            (_, false, _) => report.add(id, Status::Skip, "SKIP (inactive)"),
            ("clean", ..) => checks::clean::check(&mut report, &repo, &args.candidate),
            (_, _, false) => {
                let why = parent_error
                    .as_deref()
                    .unwrap_or("candidate did not resolve");
                report.add(id, Status::Fail, why)
            }
            ("harness", ..) => checks::harness::check(&mut report, &repo, candidate),
            ("protected", ..) => checks::protected::check_allowing(
                &mut report,
                &repo,
                parent,
                candidate,
                &args.allow_protected_edits,
            ),
            ("targets", ..) => checks::targets::check_allowing(
                &mut report,
                &repo,
                parent,
                candidate,
                &args.allow_protected_edits,
                &args.allow_new_member,
            ),
            ("size", ..) => checks::size::check_with(
                &mut report,
                &repo,
                parent,
                candidate,
                args.allow_large_step.as_deref(),
            ),
            ("red_green", ..) => checks::red_green::check_flags_limited(
                &mut report,
                &repo,
                (parent, candidate),
                &red_flags,
                &lists.red_green_allowed,
                None,
                lists.parent_run_limit,
            ),
            ("tests", ..) => checks::tests::check(
                &mut report,
                &repo,
                (parent, candidate),
                &lists.answer_failures,
                &lists.answer_kept,
            ),
            ("static", ..) => checks::static_checks::check(&mut report, &repo, candidate),
            ("determinism", ..) => {
                checks::determinism::check(&mut report, &repo, parent, candidate, tier)
            }
            _ => report.add(id, Status::Fail, "not implemented"),
        }
    }
    env::reap_children();
    changed(&mut report, "repository");
    let dir = args.report_dir.clone().unwrap_or(repo.join("target/gate"));
    let path = dir.join(format!(
        "report-{}.md",
        &candidate[..12.min(candidate.len())]
    ));
    report.write(&path, tier)?;
    if let Some(json) = &args.emit_json {
        std::fs::write(json, remote::emit(&report).to_string())?;
    }
    for line in report.timing_lines() {
        println!("{line}");
    }
    println!("report: {}\n{}", path.display(), report.verdict(tier));
    if !args.keep_worktrees
        && !shipped
        && let Err(e) = disk::prune_gate_worktrees(&main, &used)
    {
        println!("pruning gate worktrees failed: {e:#}");
    }
    Ok(!report.failed())
}
