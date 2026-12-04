pub mod assertions;
pub mod checks;
pub mod dep_cache;
pub mod disk;
pub mod env;
pub mod git;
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
    /// Reviewer override: turn protected-file violations on this path into a recorded pass (repeatable).
    #[arg(long)]
    pub allow_protected_edits: Vec<String>,
    /// Accept this new crate (only at `crates/<name>/Cargo.toml`); repeat for several.
    #[arg(long)]
    pub allow_new_member: Vec<String>,
    /// Reviewer override: this parent test may fail in the answer-key run (repeatable); it must exist and fail.
    #[arg(long)]
    pub allow_answer_key_failure: Vec<String>,
    /// Reviewer override: accept a `--parent` that is not the candidate's first parent (recorded in the report).
    #[arg(long)]
    pub allow_foreign_parent: bool,
    /// Reviewer override: accept new scorecard baselines.
    #[arg(long)]
    pub rebaseline: bool,
    /// Debugging only: leave old gate worktrees in place instead of pruning them after the run.
    #[arg(long)]
    pub keep_worktrees: bool,
    /// Run the gate on Modal (the default when `xtask/gate.toml` sets `ENGINE_GATE_REMOTE = "modal"`).
    #[arg(long)]
    pub remote: bool,
    /// Run the gate on this machine even when `xtask/gate.toml` selects Modal (recorded in the report).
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

pub fn run(args: &GateArgs) -> Result<bool> {
    env::child_identity_from_env().map_err(anyhow::Error::msg)?;
    env::held_identity_from_env().map_err(anyhow::Error::msg)?;
    let config = config_text()?;
    let mode =
        remote::mode(args.remote, args.local, config.as_deref()).map_err(anyhow::Error::msg)?;
    // A remote gate builds nothing here but the small hash runner: no lock, no disk guard (which could prune
    // another gate's worktrees without the lock) and no gate worktrees.
    let shipped = mode == remote::Mode::Remote;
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
            for target in dep_cache::targets(&pw, &cw, false) {
                if let Err(e) = cache.seed(&target, child) {
                    println!("dependency cache seed failed, building from scratch: {e}");
                    break;
                }
            }
        } else {
            println!("candidate Cargo.lock differs from the judge's; building from scratch");
        }
    }
    let registry: Registry = serde_json::from_str(include_str!("../../registry.json"))?;
    let listed: Vec<(String, bool)> = registry
        .checks
        .iter()
        .map(|e| (e.id.clone(), e.active))
        .collect();
    if shipped && ready {
        checks::clean::check(&mut report, &repo, &args.candidate);
        match report.failed() {
            true => {
                let why = "not shipped: a local identity check failed".to_string();
                remote::merge(&mut report, Err(why), Ok(Vec::new()), &listed);
            }
            false => remote::ship(&mut report, &repo, args, parent, candidate, &listed),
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
    for Entry { id, active } in registry.checks.iter().filter(|_| !(shipped && ready)) {
        env::reap_children();
        changed(&mut report, "repository");
        match (id.as_str(), *active, ready) {
            (_, false, _) => report.add(id, Status::Skip, "SKIP (inactive)"),
            ("clean", ..) => checks::clean::check(&mut report, &repo, &args.candidate),
            (_, _, false) => {
                let why = parent_error
                    .as_deref()
                    .unwrap_or("candidate did not resolve");
                report.add(id, Status::Fail, why)
            }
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
            ("size", ..) => checks::size::check(&mut report, &repo, parent, candidate),
            ("red_green", ..) if args.coverage_only.is_some() => {
                let why = args.coverage_only.as_deref().unwrap_or_default();
                checks::red_green::check_coverage_only(
                    &mut report,
                    &repo,
                    parent,
                    candidate,
                    why,
                    args.no_test_reason.as_deref(),
                )
            }
            ("red_green", ..) => checks::red_green::check(
                &mut report,
                &repo,
                parent,
                candidate,
                args.no_test_reason.as_deref(),
            ),
            ("tests", ..) => checks::tests::check(
                &mut report,
                &repo,
                parent,
                candidate,
                &args.allow_answer_key_failure,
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
    println!("report: {}\n{}", path.display(), report.verdict(tier));
    if !args.keep_worktrees
        && !shipped
        && let Err(e) = disk::prune_gate_worktrees(&main, &used)
    {
        println!("pruning gate worktrees failed: {e:#}");
    }
    Ok(!report.failed())
}
