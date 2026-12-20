use super::harness::is_harness_path;
use crate::gate::git::{git, git_bytes, verify_checkout, worktree};
use crate::gate::limit::{DEFAULT_PARENT_RUN_LIMIT, hang_detail, run_limited, unfinished};
use crate::gate::report::{Report, Status};
use anyhow::{Result, bail};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

#[derive(Debug, PartialEq, Eq)]
pub enum RedResult {
    Assertion,
    /// The test does not compile on the parent. It compiles and passes on the candidate, so it needs code the
    /// candidate adds: a missing item (E0425), a missing trait impl (E0277, E0369), a missing trait method
    /// (E0407) or a changed signature (E0308) alike (F-73).
    MissingSymbols,
    /// The parent run failed without a panic or any compiler error code.
    OtherCompileError(Vec<String>),
    Passed,
}

/// What running a new test against the parent's code looked like.
pub fn classify_parent_run(cargo_output: &str, exit_ok: bool) -> RedResult {
    if exit_ok {
        return RedResult::Passed;
    }
    if cargo_output.contains("panicked at") {
        return RedResult::Assertion;
    }
    let mut codes: Vec<String> = Vec::new();
    for part in cargo_output.split("error[").skip(1) {
        let code = part.split(']').next().unwrap_or("").to_string();
        if !codes.contains(&code) {
            codes.push(code);
        }
    }
    if codes.is_empty() {
        RedResult::OtherCompileError(codes)
    } else {
        RedResult::MissingSymbols
    }
}

pub struct TestFile {
    pub status: String,
    pub path: String,
    pub krate: String,
    pub stem: String,
}

/// Added or modified integration test files (`tests/<stem>.rs`) in a `git diff --name-status -z` listing.
pub fn changed_test_files(name_status: &str) -> Vec<TestFile> {
    let mut found = Vec::new();
    let mut fields = name_status.split('\0');
    while let (Some(status), Some(path)) = (fields.next(), fields.next()) {
        let parts: Vec<&str> = path.split('/').collect();
        let (krate, rest) = match parts.as_slice() {
            ["xtask", "tests", rest] => ("xtask", rest),
            ["crates", krate, "tests", rest] => (*krate, rest),
            _ => continue,
        };
        if let (true, Some(stem)) = ("AM".contains(status), rest.strip_suffix(".rs")) {
            let (status, path) = (status.to_string(), path.to_string());
            found.push(TestFile {
                status,
                path,
                krate: krate.into(),
                stem: stem.into(),
            });
        }
    }
    found
}

/// Added or modified files under a `tests/` directory that are not test targets themselves (`tests/support/**`,
/// data files, nested directories), as `(status, path)`.
pub fn changed_support_files(name_status: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut fields = name_status.split('\0');
    while let (Some(status), Some(path)) = (fields.next(), fields.next()) {
        let parts: Vec<&str> = path.split('/').collect();
        let rest = match parts.as_slice() {
            ["xtask", "tests", rest @ ..] | ["crates", _, "tests", rest @ ..] => rest,
            _ => continue,
        };
        let target = rest.len() == 1 && rest[0].ends_with(".rs");
        if "AM".contains(status) && !target && !is_harness_path(path) {
            found.push((status.to_string(), path.to_string()));
        }
    }
    found
}

/// Why a `--coverage-only` commit is not one: every change other than an added test-dir file or an edit of
/// `docs/LOG.md`, as `<status> <path>`.
pub fn coverage_only_violations(name_status: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut fields = name_status.split('\0');
    while let (Some(status), Some(path)) = (fields.next(), fields.next()) {
        let parts: Vec<&str> = path.split('/').collect();
        let test_dir = matches!(
            parts.as_slice(),
            ["xtask", "tests", _, ..] | ["crates", _, "tests", _, ..]
        );
        let log = path == "docs/LOG.md" && status != "D";
        let harness = status == "M" && is_harness_path(path);
        if !(log || (status == "A" && test_dir) || harness) {
            found.push(format!("{status} {path}"));
        }
    }
    found
}

/// Runs cargo in `dir` (optionally with its own target directory); returns success and combined output.
pub(crate) fn cargo(dir: &Path, args: &[&str], target: Option<&Path>) -> (bool, String) {
    let mut cmd = cargo_command(dir, args, target);
    let started = std::time::Instant::now();
    let ran = cmd.output();
    let label = crate::gate::report::command_label("cargo", args, dir);
    println!(
        "{}",
        crate::gate::report::timed_line(&label, started.elapsed().as_secs_f64())
    );
    match ran {
        Ok(o) => {
            let text = format!(
                "{}{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            );
            (o.status.success(), text)
        }
        Err(e) => (false, format!("cargo: {e}")),
    }
}

/// The scrubbed cargo command `cargo` runs.
fn cargo_command(dir: &Path, args: &[&str], target: Option<&Path>) -> Command {
    let mut cmd = Command::new("cargo");
    cmd.current_dir(dir).args(args);
    crate::gate::env::scrub(&mut cmd);
    // Never inherit a target directory: a gate run inside a gate (a test) must build in its own.
    match target {
        Some(t) => cmd.env("CARGO_TARGET_DIR", t),
        None => cmd.env_remove("CARGO_TARGET_DIR"),
    };
    cmd
}

/// Builds the new test on the parent without a limit, then runs it for at most `limit` (GG-1). A run the limit ends
/// is an error naming the tests that never finished, read from a `--list` of the same binary.
fn parent_run(
    pw: &Path,
    args: &[String],
    target: Option<&Path>,
    path: &str,
    limit: Duration,
) -> Result<(bool, String)> {
    let split = args.iter().position(|a| a == "--").unwrap_or(args.len());
    let mut build: Vec<&str> = args[..split].iter().map(String::as_str).collect();
    build.push("--no-run");
    let (built, out) = cargo(pw, &build, target);
    if !built {
        return Ok((false, out));
    }
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let started = std::time::Instant::now();
    let run = run_limited(&mut cargo_command(pw, &refs, target), limit)?;
    let label = crate::gate::report::command_label("cargo", &refs, pw);
    println!(
        "{}",
        crate::gate::report::timed_line(&label, started.elapsed().as_secs_f64())
    );
    if !run.timed_out {
        return Ok((run.ok, run.output));
    }
    let mut list = refs.clone();
    if split == args.len() {
        list.push("--");
    }
    list.push("--list");
    let listed = run_limited(&mut cargo_command(pw, &list, target), limit)?;
    let names = unfinished(&listed.output, &run.output);
    bail!("{}", hang_detail(path, &names, limit.as_secs()))
}

/// Runs `sh -c script sh args..` in `dir` as a scrubbed child, so file changes in a checkout are made with the
/// children's identity and never by the gate process itself.
fn in_child(dir: &Path, script: &str, args: &[&str]) -> Result<()> {
    let mut cmd = Command::new("sh");
    crate::gate::env::scrub(&mut cmd);
    let out = cmd
        .current_dir(dir)
        .arg("-c")
        .arg(script)
        .arg("sh")
        .args(args)
        .output()?;
    if !out.status.success() {
        bail!("{script}: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(())
}

/// Puts the parent worktree back exactly as it was, however the red run ends (error, panic or early return).
pub(crate) struct Restore<'a>(pub(crate) &'a Path, pub(crate) &'a [(String, String)]);

impl Drop for Restore<'_> {
    fn drop(&mut self) {
        for (status, path) in self.1 {
            let done = if status == "A" {
                in_child(self.0, "rm -f -- \"$1\"", &[path])
            } else {
                git(self.0, &["checkout", "--", path]).map(drop)
            };
            if let Err(e) = done {
                println!("could not restore {path}: {e:#}");
            }
        }
    }
}

pub fn red_then_green(
    repo: &Path,
    parent: &str,
    candidate: &str,
    f: &TestFile,
    support: &[(String, String)],
) -> Result<String> {
    let limit = DEFAULT_PARENT_RUN_LIMIT;
    run_both(
        repo,
        parent,
        candidate,
        f,
        support,
        (Parent::Red, limit),
        None,
    )
}

/// Runs the new test `f` on the parent (with the candidate's test files copied in), then on the candidate. The parent
/// run must be red, or green when `coverage` is set; the candidate run must be green.
fn run_both(
    repo: &Path,
    parent: &str,
    candidate: &str,
    f: &TestFile,
    support: &[(String, String)],
    (want, limit): (Parent, Duration),
    suffix: Option<&str>,
) -> Result<String> {
    let (pw, cw) = (worktree(repo, parent)?, worktree(repo, candidate)?);
    let target = suffix.map(|s| {
        (
            crate::gate::parallel::target(&pw, s),
            crate::gate::parallel::target(&cw, s),
        )
    });
    let (parent_target, candidate_target) = match &target {
        Some((p, c)) => (Some(p.as_path()), Some(c.as_path())),
        None => (None, None),
    };
    let name = package_name(&cw, &f.krate)?;
    // Every test runs with the crate's extra features on, read from each tree's own manifest (GF-1).
    let features = crate::gate::features::package_extras(&cw, &name)?;
    let args = run_args(
        &name,
        f,
        suite_path(&cw, &f.krate).is_file().then_some(true),
        &features,
    );
    let manifest = if f.krate == "xtask" {
        "xtask".to_string()
    } else {
        format!("crates/{}", f.krate)
    };
    let mut needs_tests = false;
    let red = if pw.join(&manifest).join("Cargo.toml").exists() {
        let dir = format!("{manifest}/tests/");
        let mut copied = vec![(f.status.clone(), f.path.clone())];
        copied.extend(support.iter().filter(|(_, p)| p.starts_with(&dir)).cloned());
        let harness = suite_path(&pw, &f.krate).is_file();
        let rel = suite_rel(&f.krate);
        if harness {
            copied.push(("M".into(), rel.clone()));
        }
        let restore = Restore(&pw, &copied);
        for (_, path) in &copied {
            // A child (the unprivileged user in the remote container) writes it, never the gate itself.
            let spec = format!("{candidate}:{path}");
            let script = "mkdir -p -- \"$(dirname -- \"$1\")\" && git show \"$2\" > \"$1\"";
            in_child(&pw, script, &[path, &spec])?;
        }
        if harness {
            write_temp_harness(&pw, &rel, &f.stem)?;
        }
        let parent_name = package_name(&pw, &f.krate)?;
        let parent_features = crate::gate::features::package_extras(&pw, &parent_name)?;
        let parent_args = run_args(&parent_name, f, harness.then_some(true), &parent_features);
        let ran = parent_run(&pw, &parent_args, parent_target, &f.path, limit);
        drop(restore);
        let (ok, out) = ran?;
        verify_checkout(repo, &pw, parent)?;
        let new_feature = features.iter().any(|f| !parent_features.contains(f));
        let ran_none = out.contains("test result: ok.") && super::tests::passed(&out) == 0;
        match classify_parent_run(&out, ok) {
            // The file compiled to nothing on the parent because it needs a feature only the candidate declares.
            // Only for a test that must be red: an authorized edit never stands in for one.
            RedResult::Passed if want == Parent::Red && new_feature && ran_none => {
                needs_tests = true;
                RedResult::MissingSymbols
            }
            red => red,
        }
    } else {
        RedResult::MissingSymbols
    };
    // In the parallel stage the candidate side builds in red_green's own checkout: a harness crate's single-module
    // harness is written into the tree being built, and `tests` and `static` read the shared candidate worktree at
    // the same time, so a write there could make them build fewer modules.
    let cw = candidate_checkout(repo, candidate, suffix)?;
    let harness = suite_path(&cw, &f.krate).is_file();
    match (&red, want) {
        (RedResult::Passed, Parent::Green | Parent::Either | Parent::Authorized) => {
            return green(
                &cw,
                &args,
                f,
                "passes on both",
                true,
                candidate_target,
                harness.then_some((suite_rel(&f.krate), f.stem.clone())),
            );
        }
        (RedResult::Assertion | RedResult::MissingSymbols, Parent::Red | Parent::Authorized)
        | (RedResult::MissingSymbols, Parent::Either) => {}
        (other, Parent::Green) => bail!(
            "{}: a coverage-only test must pass on the parent, got {other:?}",
            f.path
        ),
        (other, Parent::Either) => bail!(
            "{}: a refactor test must pass on the parent, or fail to compile there (a new API); an assertion failure means behavior changed, got {other:?}",
            f.path
        ),
        (other, Parent::Red | Parent::Authorized) => bail!(
            "{}: expected an assertion failure or a compile failure on the parent, got {other:?}",
            f.path
        ),
    }
    green(
        &cw,
        &args,
        f,
        &match features.as_slice() {
            [] => format!("{red:?}"),
            on => format!("{red:?}; features {}", on.join(",")),
        },
        needs_tests,
        candidate_target,
        harness.then_some((suite_rel(&f.krate), f.stem.clone())),
    )
}

/// The checkout red_green builds the candidate in: the shared candidate worktree in the sequential gate (`suffix`
/// None), or `.worktrees/gate-<suffix>-<sha>`, a detached checkout of its own, in the parallel stage. The target
/// directory does not move (`<candidate worktree>/target/<suffix>`, the seeded one); only the sources do.
pub fn candidate_checkout(repo: &Path, candidate: &str, suffix: Option<&str>) -> Result<PathBuf> {
    let Some(suffix) = suffix else {
        return worktree(repo, candidate);
    };
    let root = crate::gate::git::main_root(repo)?;
    let path = root.join(".worktrees").join(format!(
        "gate-{suffix}-{}",
        &candidate[..12.min(candidate.len())]
    ));
    if path.exists() {
        verify_checkout(repo, &path, candidate)?;
    } else {
        let p = path.to_string_lossy().into_owned();
        git(&root, &["worktree", "add", "-f", "--detach", &p, candidate])?;
    }
    Ok(path)
}

/// Removes red_green's own candidate checkout after a parallel-stage run (nothing to do in the sequential gate).
fn remove_candidate_checkout(repo: &Path, candidate: &str, suffix: Option<&str>) {
    let Some(suffix) = suffix else { return };
    let Ok(root) = crate::gate::git::main_root(repo) else {
        return;
    };
    let path = root.join(".worktrees").join(format!(
        "gate-{suffix}-{}",
        &candidate[..12.min(candidate.len())]
    ));
    if path.exists() {
        let p = path.to_string_lossy().into_owned();
        if let Err(e) = git(&root, &["worktree", "remove", "--force", &p]) {
            println!("could not remove {p}: {e:#}");
        }
    }
}

fn suite_rel(krate: &str) -> String {
    if krate == "xtask" {
        "xtask/tests/suite/main.rs".into()
    } else {
        format!("crates/{krate}/tests/suite/main.rs")
    }
}

fn suite_path(root: &Path, krate: &str) -> std::path::PathBuf {
    root.join(suite_rel(krate))
}

fn run_args(name: &str, f: &TestFile, harness: Option<bool>, features: &[String]) -> Vec<String> {
    let mut args: Vec<String> = ["test", "-p", name].into_iter().map(String::from).collect();
    if !features.is_empty() {
        args.push("--features".into());
        args.push(features.join(","));
    }
    args.push("--test".into());
    match harness {
        Some(_) => {
            args.push(format!("{}_tests", name.replace('-', "_")));
            args.push("--".into());
            args.push(format!("{}::", f.stem));
        }
        None => args.push(f.stem.clone()),
    }
    args
}

/// Writes a one-module harness as the unprivileged child, never as the gate process.
pub(crate) fn write_temp_harness(dir: &Path, rel: &str, stem: &str) -> Result<()> {
    let content = format!("#[path = \"../{stem}.rs\"]\nmod {stem};\n");
    let script = "mkdir -p -- \"$(dirname -- \"$1\")\" && printf '%s' \"$2\" > \"$1\"";
    in_child(dir, script, &[rel, &content])
}

/// Runs the test on the candidate; it must pass, and with `needs_tests` it must also run at least one test.
fn green(
    cw: &Path,
    args: &[String],
    f: &TestFile,
    note: &str,
    needs_tests: bool,
    target: Option<&Path>,
    harness: Option<(String, String)>,
) -> Result<String> {
    let entries: Vec<(String, String)> = harness
        .as_ref()
        .map(|(rel, _)| vec![("M".to_string(), rel.clone())])
        .unwrap_or_default();
    let restore = Restore(cw, &entries);
    if let Some((rel, stem)) = &harness {
        write_temp_harness(cw, rel, stem)?;
    }
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let (ok, out) = cargo(cw, &refs, target);
    drop(restore);
    if ok && needs_tests && super::tests::passed(&out) == 0 {
        bail!("{}: has no tests", f.path);
    }
    if !ok {
        bail!(
            "{}: fails on the candidate:\n{}",
            f.path,
            out.lines().rev().take(15).collect::<Vec<_>>().join("\n")
        );
    }
    Ok(format!("{} ({note})", f.path))
}

fn package_name(root: &Path, krate: &str) -> Result<String> {
    let dir = if krate == "xtask" {
        root.join("xtask")
    } else {
        root.join("crates").join(krate)
    };
    let text = std::fs::read_to_string(dir.join("Cargo.toml"))?;
    let line = text.lines().find(|l| l.trim_start().starts_with("name"));
    match line.and_then(|l| l.split('"').nth(1)) {
        Some(name) => Ok(name.into()),
        None => bail!("no package name in {krate}/Cargo.toml"),
    }
}

pub fn check(
    report: &mut Report,
    repo: &Path,
    parent: &str,
    candidate: &str,
    no_test_reason: Option<&str>,
) {
    check_with_target(report, repo, parent, candidate, no_test_reason, None)
}

pub fn check_with_target(
    report: &mut Report,
    repo: &Path,
    parent: &str,
    candidate: &str,
    no_test_reason: Option<&str>,
    suffix: Option<&str>,
) {
    let c = (parent, candidate);
    let limit = DEFAULT_PARENT_RUN_LIMIT;
    plain(report, repo, c, (no_test_reason, limit), &[], suffix)
}

/// Plain red/green: every changed test file fails on the parent and passes on the candidate, except that a file in
/// `allowed` (an edit authorized with `--allow-protected-edits`) may pass on both. At least one file must still be
/// red, so an authorized edit never stands in for a test of the new behavior.
fn plain(
    report: &mut Report,
    repo: &Path,
    (parent, candidate): (&str, &str),
    (no_test_reason, limit): (Option<&str>, Duration),
    allowed: &[String],
    suffix: Option<&str>,
) {
    let listing = git_bytes(
        repo,
        &[
            "diff",
            "--name-status",
            "-z",
            "--no-renames",
            parent,
            candidate,
        ],
    );
    let listing = match listing {
        Ok(raw) => String::from_utf8_lossy(&raw).into_owned(),
        Err(e) => return report.add("red_green", Status::Fail, &format!("{e:#}")),
    };
    let (files, support) = (
        changed_test_files(&listing),
        changed_support_files(&listing),
    );
    if files.is_empty() {
        return match no_test_reason {
            Some(why) => report.add(
                "red_green",
                Status::Pass,
                &format!("no test file changed; reason: {why}"),
            ),
            None => report.add(
                "red_green",
                Status::Fail,
                "no test file added or changed (use --no-test-reason TEXT if none applies)",
            ),
        };
    }
    let mut done = Vec::new();
    let mut red = 0;
    for f in &files {
        let authorized = f.status == "M" && allowed.contains(&f.path);
        let want = if authorized {
            Parent::Authorized
        } else {
            Parent::Red
        };
        match run_both(repo, parent, candidate, f, &support, (want, limit), suffix) {
            Ok(line) => {
                red += usize::from(!line.ends_with("(passes on both)"));
                done.push(line);
            }
            Err(e) => return report.add("red_green", Status::Fail, &format!("{e:#}")),
        }
    }
    if red == 0 {
        let msg = format!(
            "no changed test fails on the parent; authorized edits that pass on both do not test the new behavior: {}",
            done.join(", ")
        );
        return report.add("red_green", Status::Fail, &msg);
    }
    report.add(
        "red_green",
        Status::Pass,
        &format!("red on parent, green on candidate: {}", done.join(", ")),
    );
}

/// The red_green flags a reviewer may pass, at most one of `coverage_only` and `refactor`.
#[derive(Clone, Debug, Default)]
pub struct RedFlags {
    pub no_test_reason: Option<String>,
    pub coverage_only: Option<String>,
    pub refactor: Option<String>,
}

/// The red_green row under `flags`, in the serial path (`suffix` None) or in a parallel job's own target.
pub fn check_flags(
    report: &mut Report,
    repo: &Path,
    parent: &str,
    candidate: &str,
    flags: &RedFlags,
    suffix: Option<&str>,
) {
    check_flags_allowing(report, repo, (parent, candidate), flags, &[], suffix)
}

/// [`check_flags`], where a plain red/green also accepts an `allowed` (`--allow-protected-edits`) test file that
/// passes on both sides, as long as another changed test is red.
pub fn check_flags_allowing(
    report: &mut Report,
    repo: &Path,
    (parent, candidate): (&str, &str),
    flags: &RedFlags,
    allowed: &[String],
    suffix: Option<&str>,
) {
    let limit = DEFAULT_PARENT_RUN_LIMIT;
    check_flags_limited(
        report,
        repo,
        (parent, candidate),
        flags,
        allowed,
        suffix,
        limit,
    )
}

/// [`check_flags_allowing`], where each run of a changed test on the parent may take at most `limit` (GG-1).
pub fn check_flags_limited(
    report: &mut Report,
    repo: &Path,
    (parent, candidate): (&str, &str),
    flags: &RedFlags,
    allowed: &[String],
    suffix: Option<&str>,
    limit: Duration,
) {
    if let Some(detail) = static_test_finding(repo, (parent, candidate)) {
        return report.add("red_green", Status::Fail, &detail);
    }
    let no_test = flags.no_test_reason.as_deref();
    match (&flags.coverage_only, &flags.refactor) {
        (Some(_), Some(_)) => report.add(
            "red_green",
            Status::Fail,
            "--refactor cannot be combined with --coverage-only",
        ),
        (Some(why), None) => passing_both(
            report,
            repo,
            (parent, candidate),
            Kind::Coverage,
            why,
            (no_test, limit),
            suffix,
        ),
        (None, Some(why)) => passing_both(
            report,
            repo,
            (parent, candidate),
            Kind::Refactor,
            why,
            (no_test, limit),
            suffix,
        ),
        (None, None) => plain(
            report,
            repo,
            (parent, candidate),
            (no_test, limit),
            allowed,
            suffix,
        ),
    }
    remove_candidate_checkout(repo, candidate, suffix);
}

/// The first static finding in an added or changed test file of the candidate, as the red_green failure: a path into a
/// sibling test module (GG-4), or a temp path its tests share because it is built only from the process id (GG-2).
/// Checked before anything builds; an unreadable listing or file is left to the runs that follow, which fail on it
/// themselves.
fn static_test_finding(repo: &Path, (parent, candidate): (&str, &str)) -> Option<String> {
    let args = [
        "diff",
        "--name-status",
        "-z",
        "--no-renames",
        parent,
        candidate,
    ];
    let listing = String::from_utf8_lossy(&git_bytes(repo, &args).ok()?).into_owned();
    changed_test_files(&listing).iter().find_map(|f| {
        let raw = git_bytes(repo, &["show", &format!("{candidate}:{}", f.path)]).ok()?;
        let text = String::from_utf8_lossy(&raw);
        if let Some((line, what)) = super::test_imports::sibling_imports(&text).first() {
            return Some(super::test_imports::sibling_import_detail(
                &f.path, *line, what,
            ));
        }
        let shared = super::temp_paths::shared_temp_paths(&text);
        let literal = shared.first()?;
        Some(super::temp_paths::shared_temp_path_detail(&f.path, literal))
    })
}

/// `--coverage-only <why>`: the commit adds only new test-dir files (and may edit `docs/LOG.md`), and every new test
/// file passes on the parent and on the candidate. Any other change fails.
pub fn check_coverage_only(
    report: &mut Report,
    repo: &Path,
    parent: &str,
    candidate: &str,
    why: &str,
    no_test_reason: Option<&str>,
) {
    let c = (parent, candidate);
    let limits = (no_test_reason, DEFAULT_PARENT_RUN_LIMIT);
    passing_both(report, repo, c, Kind::Coverage, why, limits, None)
}

/// What a changed test must do on the parent.
#[derive(Clone, Copy, PartialEq)]
enum Parent {
    /// Fail by assertion or missing symbols (plain red/green).
    Red,
    /// Pass (`--coverage-only`).
    Green,
    /// Pass, or fail by missing symbols only (`--refactor`: kept behavior passes, a new API is red; an assertion
    /// failure would mean behavior changed).
    Either,
    /// Anything a plain red/green accepts, or pass: an existing test a reviewer authorized editing with
    /// `--allow-protected-edits`, whose edit may only adjust a fixture the new behavior would otherwise change.
    Authorized,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// `--coverage-only`: only new tests, for behavior that already exists.
    Coverage,
    /// `--refactor`: any change that keeps behavior; every added or changed test file passes on both sides.
    Refactor,
}

fn passing_both(
    report: &mut Report,
    repo: &Path,
    (parent, candidate): (&str, &str),
    kind: Kind,
    why: &str,
    (no_test_reason, limit): (Option<&str>, Duration),
    suffix: Option<&str>,
) {
    let (flag, label, needs) = match kind {
        Kind::Coverage => (
            "--coverage-only",
            "coverage-only",
            "at least one new test file",
        ),
        Kind::Refactor => ("--refactor", "refactor", "at least one changed test file"),
    };
    let args = [
        "diff",
        "--name-status",
        "-z",
        "--no-renames",
        parent,
        candidate,
    ];
    let listing = match git_bytes(repo, &args) {
        Ok(raw) => String::from_utf8_lossy(&raw).into_owned(),
        Err(e) => return report.add("red_green", Status::Fail, &format!("{e:#}")),
    };
    let (files, support) = (
        changed_test_files(&listing),
        changed_support_files(&listing),
    );
    let other = match kind {
        Kind::Coverage => coverage_only_violations(&listing),
        Kind::Refactor => Vec::new(),
    };
    let refused = match () {
        _ if why.trim().is_empty() => Some(format!("{flag} needs a reason")),
        _ if no_test_reason.is_some() => {
            Some(format!("{flag} cannot be combined with --no-test-reason"))
        }
        _ if !other.is_empty() => Some(format!(
            "--coverage-only allows only new test files and docs/LOG.md; also changed: {}",
            other.join(", ")
        )),
        _ if files.is_empty() => Some(format!("{flag} needs {needs}")),
        _ => None,
    };
    if let Some(msg) = refused {
        return report.add("red_green", Status::Fail, &msg);
    }
    let mut done = Vec::new();
    for f in &files {
        let want = match kind {
            Kind::Coverage => Parent::Green,
            Kind::Refactor => Parent::Either,
        };
        match run_both(repo, parent, candidate, f, &support, (want, limit), suffix) {
            Ok(line) => done.push(line),
            Err(e) => return report.add("red_green", Status::Fail, &format!("{e:#}")),
        }
    }
    let msg = format!("{label}: {why}: {}", done.join(", "));
    report.add("red_green", Status::Pass, &msg);
}
