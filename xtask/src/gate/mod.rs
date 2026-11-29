pub mod assertions;
pub mod checks;
pub mod git;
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
    /// Reviewer override: turn protected-file violations into a recorded pass.
    #[arg(long)]
    pub allow_protected_edits: bool,
    /// Reviewer override: accept new scorecard baselines.
    #[arg(long)]
    pub rebaseline: bool,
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

/// Held for the whole run. A gate started by a test inside a gate (the `tests` check sets the variable) must not
/// wait for the lock its parent holds.
fn lock() -> Result<Option<File>> {
    if std::env::var_os("ENGINE_GATE_RUNNING").is_some() {
        return Ok(None);
    }
    let home = std::env::var_os("HOME").context("HOME is not set")?;
    let path = Path::new(&home).join(".engine-gate.lock");
    let file = File::create(path)?;
    match file.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => {
            println!("another gate is running; waiting for ~/.engine-gate.lock");
            file.lock()?;
        }
        Err(TryLockError::Error(e)) => return Err(e.into()),
    }
    Ok(Some(file))
}

pub fn run(args: &GateArgs) -> Result<bool> {
    let repo = PathBuf::from(git::git(Path::new("."), &["rev-parse", "--show-toplevel"])?.trim());
    let _lock = lock()?;
    let mut report = Report::default();
    let resolved = git::resolve(&repo, &args.candidate);
    let mut names = ("unresolved".to_string(), String::new());
    let mut parent_error = None;
    if let Ok(candidate) = &resolved {
        let parent = args.parent.clone().unwrap_or(format!("{candidate}^"));
        match git::resolve(&repo, &parent) {
            Ok(parent) => {
                // Each gets its own detached checkout (and so its own CARGO_TARGET_DIR at `<worktree>/target`), made once.
                git::worktree(&repo, &parent)?;
                git::worktree(&repo, candidate)?;
                names = (candidate.clone(), parent);
            }
            Err(e) => {
                names.0 = candidate.clone();
                parent_error = Some(format!("parent {parent} did not resolve: {e:#}"));
            }
        }
    }
    let ready = resolved.is_ok() && parent_error.is_none();
    let (candidate, parent) = &names;
    let registry: Registry = serde_json::from_str(include_str!("../../registry.json"))?;
    for Entry { id, active } in &registry.checks {
        match (id.as_str(), *active, ready) {
            (_, false, _) => report.add(id, Status::Skip, "SKIP (inactive)"),
            ("clean", ..) => checks::clean::check(&mut report, &repo, &args.candidate),
            (_, _, false) => {
                let why = parent_error
                    .as_deref()
                    .unwrap_or("candidate did not resolve");
                report.add(id, Status::Fail, why)
            }
            ("protected", ..) => checks::protected::check(
                &mut report,
                &repo,
                parent,
                candidate,
                args.allow_protected_edits,
            ),
            ("size", ..) => checks::size::check(&mut report, &repo, parent, candidate),
            ("red_green", ..) => checks::red_green::check(
                &mut report,
                &repo,
                parent,
                candidate,
                args.no_test_reason.as_deref(),
            ),
            ("tests", ..) => checks::tests::check(&mut report, &repo, parent, candidate),
            ("static", ..) => checks::static_checks::check(&mut report, &repo, candidate),
            _ => report.add(id, Status::Fail, "not implemented"),
        }
    }
    let tier = if args.full { Tier::Full } else { Tier::Step };
    let path = repo.join(format!(
        "target/gate/report-{}.md",
        &candidate[..12.min(candidate.len())]
    ));
    report.write(&path, tier)?;
    println!("report: {}\n{}", path.display(), report.verdict(tier));
    Ok(!report.failed())
}
