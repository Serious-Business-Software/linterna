use super::harness::{HARNESS, read_harness};
use super::red_green::{Restore, cargo, write_temp_harness};
use super::static_checks::metadata;
use crate::gate::git::{git, worktree};
use crate::gate::report::{Report, Status};
use anyhow::{Result, bail};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Sum of the `N passed` counts in `test result: ok.` lines.
pub fn passed(output: &str) -> u32 {
    let lines = output
        .lines()
        .filter_map(|l| l.strip_prefix("test result: ok. "));
    lines
        .filter_map(|l| l.split(' ').next()?.parse::<u32>().ok())
        .sum()
}

fn tail(out: &str) -> String {
    out.lines()
        .rev()
        .take(25)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect::<Vec<_>>()
        .join("\n")
}

/// What a failed test run shows: from libtest's first `failures:` section (the failing tests and their panics),
/// at most 25 lines, or the last 25 lines when there is none (a build error).
pub fn failure_detail(out: &str) -> String {
    match out.find("\nfailures:\n") {
        Some(i) => out[i + 1..].lines().take(25).collect::<Vec<_>>().join("\n"),
        None => tail(out),
    }
}

/// The packages a failed `cargo test --workspace` names, from cargo's own `could not compile `<pkg>`` and
/// `to rerun pass `-p <pkg> ...`` lines.
pub fn failed_packages(out: &str) -> std::collections::BTreeSet<String> {
    let mut found = std::collections::BTreeSet::new();
    for line in out.lines() {
        for marker in ["could not compile `", "to rerun pass `-p "] {
            if let Some(rest) = line.split(marker).nth(1) {
                let name: String = rest
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
                    .collect();
                if !name.is_empty() {
                    found.insert(name);
                }
            }
        }
    }
    found
}

/// Rebuilds each failing harness crate one module at a time in the answer-key tree and names the modules that fail.
/// Only the packages cargo named as failing are rebuilt, so a failure never costs a rebuild of every harness module.
fn harness_module_failures(
    tree: &Path,
    target: &Path,
    failed: &std::collections::BTreeSet<String>,
    features: &[String],
) -> Result<Vec<String>, String> {
    let meta = metadata(tree).map_err(|e| format!("{e:#}"))?;
    let packages = meta["packages"]
        .as_array()
        .ok_or_else(|| "no packages in metadata".to_string())?;
    let mut found = Vec::new();
    for package in packages {
        let name = package["name"].as_str().unwrap_or("?");
        if !failed.contains(name) {
            continue;
        }
        let Some(manifest) = package["manifest_path"].as_str() else {
            continue;
        };
        let root = Path::new(manifest).parent().unwrap_or(Path::new(""));
        if !root.starts_with(tree) {
            continue;
        }
        let modules = match read_harness(root) {
            Ok(Some(modules)) => modules,
            Ok(None) => continue,
            Err(e) => {
                found.push(format!("{name}: cannot read harness: {e:#}"));
                continue;
            }
        };
        let rel = match root.strip_prefix(tree) {
            Ok(rel) => format!("{}/{HARNESS}", rel.display()),
            Err(_) => {
                found.push(format!("{name}: harness is outside the answer-key tree"));
                continue;
            }
        };
        let entries = vec![("M".to_string(), rel.clone())];
        let restore = Restore(tree, &entries);
        let binary = format!("{}_tests", name.replace('-', "_"));
        for stem in modules {
            if let Err(e) = write_temp_harness(tree, &rel, &stem) {
                found.push(format!("{binary}::{stem}: cannot write its harness: {e:#}"));
                continue;
            }
            let joined = features.join(",");
            let mut args = vec!["test", "-p", name, "--test", &binary];
            if !features.is_empty() {
                args.extend(["--features", &joined]);
            }
            let (ok, out) = cargo(tree, &args, Some(target));
            if !ok {
                let kind = if out.contains("could not compile") || out.contains("error[") {
                    "does not compile"
                } else {
                    "fails"
                };
                found.push(format!("{binary}::{stem} {kind}: {}", failure_detail(&out)));
            }
        }
        drop(restore);
    }
    Ok(found)
}

fn suite(repo: &Path, candidate: &str) -> Result<Result<String, String>> {
    let cw = worktree(repo, candidate)?;
    let mut counts = Vec::new();
    for args in [
        ["test", "--workspace", ""],
        ["test", "--workspace", "--release"],
    ] {
        let args: Vec<&str> = args.into_iter().filter(|a| !a.is_empty()).collect();
        let (ok, out) = cargo(&cw, &args, None);
        if !ok {
            return Ok(Err(format!(
                "`cargo {}` failed:\n{}",
                args.join(" "),
                failure_detail(&out)
            )));
        }
        counts.push(passed(&out));
    }
    let (runs, covered) = match crate::gate::features::all_on_runs(&cw) {
        Ok(found) => found,
        Err(e) => return Ok(Err(format!("cannot read the crates' features: {e:#}"))),
    };
    let mut done = format!(
        "{} passed (debug), {} passed (release)",
        counts[0], counts[1]
    );
    for (name, features) in &runs {
        let joined = features.join(",");
        let args = ["test", "-p", name, "--features", &joined];
        let (ok, out) = cargo(&cw, &args, None);
        if !ok {
            return Ok(Err(format!(
                "`cargo {}` failed:\n{}",
                args.join(" "),
                failure_detail(&out)
            )));
        }
        done.push_str(&format!(", {} passed ({name}, all features)", passed(&out)));
    }
    Ok(Ok(done + &covered_note(&covered)))
}

/// The report's note on members whose extra features the workspace run already turned on.
fn covered_note(covered: &[String]) -> String {
    match covered {
        [] => String::new(),
        names => format!(
            "; all features already on in the workspace run: {}",
            names.join(", ")
        ),
    }
}

fn is_test_path(p: &str) -> bool {
    let parts: Vec<&str> = p.split('/').collect();
    p.starts_with("xtask/tests/") || (parts[0] == "crates" && parts.get(2) == Some(&"tests"))
}

/// `<binary>::<test>` as `(binary, test)`.
pub fn split_name(name: &str) -> (&str, &str) {
    name.split_once("::").unwrap_or(("", name))
}

/// A test executable cargo built, with the package directory it runs in.
pub struct Exe {
    pub name: String,
    pub path: PathBuf,
    pub dir: PathBuf,
}

/// The test executables in the stdout of `cargo test --no-run --message-format=json`: its `compiler-artifact`
/// messages whose profile is a test profile.
pub fn test_executables(json: &str) -> Vec<Exe> {
    let messages = json
        .lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok());
    let tests =
        messages.filter(|m| m["reason"] == "compiler-artifact" && m["profile"]["test"] == true);
    tests
        .filter_map(|m| {
            let dir = Path::new(m["manifest_path"].as_str()?)
                .parent()?
                .to_path_buf();
            Some(Exe {
                name: m["target"]["name"].as_str()?.into(),
                path: m["executable"].as_str()?.into(),
                dir,
            })
        })
        .collect()
}

/// Runs a test executable directly in its package directory, retrying briefly while Linux reports the file busy
/// (F-176); returns its exit code (None if killed by a signal or it could not start) and
/// stdout.
pub fn run_exe(exe: &Exe, args: &[&str]) -> (Option<i32>, String) {
    let mut cmd = Command::new(&exe.path);
    crate::gate::env::scrub(&mut cmd);
    cmd.current_dir(&exe.dir)
        .env("CARGO_MANIFEST_DIR", &exe.dir)
        .args(args);
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let wait = std::time::Duration::from_millis(50);
    let ran = crate::gate::remote::spawn_retrying_busy(&mut cmd, 20, wait)
        .and_then(|child| child.wait_with_output());
    match ran {
        Ok(o) => (
            o.status.code(),
            String::from_utf8_lossy(&o.stdout).into_owned(),
        ),
        Err(e) => (None, format!("{}: {e}", exe.path.display())),
    }
}

/// How many tests a `--list` output names (its `name: test` lines).
pub fn list_count(listing: &str) -> usize {
    listing.lines().filter(|l| l.ends_with(": test")).count()
}

/// The reviewer override, decided by exit codes and `--list` line counts (plus libtest's summary as a second signal). Each allowed test is run alone and must
/// exit with libtest's failure code (101) and be the only entry of its `--list`. Every other executable is run
/// unfiltered and must exit 0; in the named binary, every other listed test is run alone with `--exact` and must exit 0
/// and report libtest's `1 passed` summary and be the only entry of its `--list`.
pub fn run_override(exes: &[Exe], allowed: &[String]) -> Result<String, String> {
    if exes.is_empty() {
        return Err("cargo built no test executables".into());
    }
    for name in allowed {
        let (bin, _) = split_name(name);
        let n = exes.iter().filter(|e| e.name == bin).count();
        if n != 1 {
            return Err(format!(
                "--allow-answer-key-failure {name}: `{bin}` matches {n} test executables, it must match one"
            ));
        }
    }
    for name in allowed {
        let (bin, test) = split_name(name);
        let exe = exes.iter().find(|e| e.name == bin).ok_or("unreachable")?;
        let (code, _) = run_exe(exe, &["--exact", test]);
        let (list_code, listing) = run_exe(exe, &["--exact", test, "--list"]);
        if code != Some(101) || list_code != Some(0) || list_count(&listing) != 1 {
            let why = format!("exit {code:?}, {} listed", list_count(&listing));
            return Err(format!(
                "--allow-answer-key-failure {name}: it must exist once and fail alone ({why})"
            ));
        }
    }
    for exe in exes {
        let (code, listing) = run_exe(exe, &["--list"]);
        if code != Some(0) {
            return Err(format!("{}: `--list` exited with {code:?}", exe.name));
        }
        let skips: Vec<&str> = allowed
            .iter()
            .map(|a| split_name(a))
            .filter(|(b, _)| *b == exe.name)
            .map(|b| b.1)
            .collect();
        if skips.is_empty() {
            let (code, _) = run_exe(exe, &[]);
            if code != Some(0) {
                let n = list_count(&listing);
                return Err(format!("{} ({n} tests) exited with {code:?}", exe.name));
            }
            continue;
        }
        // The named binary: every other listed test runs alone and must exit 0 and list exactly once, decided by exit
        // codes only, so printed output and an exit that depends on `--skip` in argv prove nothing.
        let listed = listing.lines().filter_map(|l| l.strip_suffix(": test"));
        for test in listed.filter(|t| !skips.contains(t)) {
            let (code, out) = run_exe(exe, &["--exact", test]);
            let (list_code, one) = run_exe(exe, &["--exact", test, "--list"]);
            // libtest's own `1 passed` summary as well, a cheap second signal beside the exit code.
            let summary = passed(&out);
            if code != Some(0) || summary != 1 || list_code != Some(0) || list_count(&one) != 1 {
                let why = format!(
                    "exit {code:?}, {summary} passed, {} listed",
                    list_count(&one)
                );
                return Err(format!("{}::{test} must pass alone ({why})", exe.name));
            }
        }
    }
    Ok(format!(
        "{} test executables passed with these failing tests skipped by reviewer override: {}",
        exes.len(),
        allowed.join(", ")
    ))
}

/// `cargo` with its stdout (cargo's own JSON) and stderr (shown in a failure report, never read as data).
fn cargo_stdout(dir: &Path, args: &[&str], target: &Path) -> (bool, String, String) {
    let mut cmd = Command::new("cargo");
    crate::gate::env::scrub(&mut cmd);
    cmd.current_dir(dir)
        .args(args)
        .env("CARGO_TARGET_DIR", target);
    let started = std::time::Instant::now();
    let ran = cmd.output();
    let label = crate::gate::report::command_label("cargo", args, dir);
    println!(
        "{}",
        crate::gate::report::timed_line(&label, started.elapsed().as_secs_f64())
    );
    match ran {
        Ok(o) => (
            o.status.success(),
            String::from_utf8_lossy(&o.stdout).into_owned(),
            String::from_utf8_lossy(&o.stderr).into_owned(),
        ),
        Err(e) => (false, String::new(), format!("cargo: {e}")),
    }
}

/// How many doc-tests `cargo test --doc --workspace -- --list` finds in `dir`; an error if it cannot list them.
pub fn doc_tests(dir: &Path, target: &Path) -> Result<usize, String> {
    let args = ["test", "--doc", "--workspace", "--", "--list"];
    match cargo_stdout(dir, &args, target) {
        (true, out, _) => Ok(list_count(&out)),
        (false, _, err) => Err(format!("cannot list doc-tests:\n{}", tail(&err))),
    }
}

/// The target the answer key builds in: the candidate worktree's own target, shared with `tests`, never a second
/// target directory. `cargo clean --workspace` removes every workspace artifact first, so the parent's test files
/// still compile against the candidate's workspace code while the third-party artifacts built for `tests` remain.
pub fn answer_target(candidate_worktree: &Path) -> PathBuf {
    candidate_worktree.join("target")
}

/// Candidate source with every test file replaced by the parent's version; every test must pass.
pub fn answer_key(repo: &Path, parent: &str, candidate: &str) -> Result<Result<String, String>> {
    answer_key_with(repo, parent, candidate, &[])
}

/// `answer_key`, with `allowed` failing tests recorded as reviewer overrides (see `run_override`).
pub fn answer_key_with(
    repo: &Path,
    parent: &str,
    candidate: &str,
    allowed: &[String],
) -> Result<Result<String, String>> {
    answer_key_keeping(repo, parent, candidate, allowed, &[])
}

/// `answer_key_with`, except that each test file in `kept` (paths a reviewer authorized with
/// `--allow-protected-edits`) keeps the candidate's version instead of the parent's. Without this a reviewed API
/// removal could never pass: the parent's copy of the edited test still calls what the candidate removed.
pub fn answer_key_keeping(
    repo: &Path,
    parent: &str,
    candidate: &str,
    allowed: &[String],
    kept: &[String],
) -> Result<Result<String, String>> {
    let path = crate::gate::git::main_root(repo)?
        .join(".worktrees")
        .join(format!("gate-answer-{}", &candidate[..12]));
    let p = path.to_string_lossy().into_owned();
    let root = crate::gate::git::main_root(repo)?;
    if path.exists() {
        git(&root, &["worktree", "remove", "--force", &p])?;
    }
    git(&root, &["worktree", "add", "-f", "--detach", &p, candidate])?;
    let result = (|| -> Result<Result<String, String>> {
        let listed = git(
            repo,
            &[
                "ls-tree",
                "-r",
                "--name-only",
                parent,
                "--",
                "crates",
                "xtask",
            ],
        )?;
        let tests: Vec<&str> = listed
            .lines()
            .filter(|l| is_test_path(l) && !kept.iter().any(|k| k == l))
            .collect();
        let note = match listed
            .lines()
            .filter(|l| kept.iter().any(|k| k == l))
            .count()
        {
            0 => String::new(),
            _ => format!(
                "; reviewer-authorized test edits kept from the candidate: {}",
                kept.join(", ")
            ),
        };
        if !tests.is_empty() {
            let mut args = vec!["checkout", parent, "--"];
            args.extend(&tests);
            git(&path, &args)?;
        }
        let target = answer_target(&worktree(repo, candidate)?);
        // The unprivileged child does the clean, like every other write in a checkout. Only workspace packages go;
        // third-party artifacts stay, which is the whole point of sharing this target with `tests`.
        let (cleaned, out) = cargo(&path, &["clean", "--workspace"], Some(&target));
        if !cleaned {
            return Ok(Err(format!(
                "cargo clean --workspace failed before the answer key:\n{}",
                failure_detail(&out)
            )));
        }
        let (runs, covered) = match crate::gate::features::all_on_runs(&path) {
            Ok(found) => found,
            Err(e) => return Ok(Err(format!("cannot read the crates' features: {e:#}"))),
        };
        if !allowed.is_empty() {
            if !runs.is_empty() {
                let names: Vec<&str> = runs.iter().map(|(n, _)| n.as_str()).collect();
                return Ok(Err(format!(
                    "{} need(s) a run with all features, which the override path does not make; --allow-answer-key-failure is refused",
                    names.join(", ")
                )));
            }
            // The override path runs test executables directly, which never includes doc-tests.
            match doc_tests(&path, &target) {
                Ok(0) => {}
                Ok(n) => {
                    return Ok(Err(format!(
                        "the workspace has {n} doc-test(s), which the override path cannot run; --allow-answer-key-failure is refused"
                    )));
                }
                Err(e) => return Ok(Err(format!("{e}; --allow-answer-key-failure is refused"))),
            }
            let args = ["test", "--workspace", "--no-run", "--message-format=json"];
            let (built, json, stderr) = cargo_stdout(&path, &args, &target);
            if !built {
                return Ok(Err(format!(
                    "cargo test --no-run failed in the answer-key tree:\n{}",
                    tail(&stderr)
                )));
            }
            return Ok(run_override(&test_executables(&json), allowed).map(|d| d + &note));
        }
        let (ok, out) = cargo(
            &path,
            &["test", "--workspace", "--no-fail-fast"],
            Some(&target),
        );
        if ok {
            let mut done = format!("{} passed against the parent's tests", passed(&out));
            for (name, features) in &runs {
                let joined = features.join(",");
                let args = ["test", "-p", name, "--features", &joined, "--no-fail-fast"];
                let (ok, out) = cargo(&path, &args, Some(&target));
                if !ok {
                    let mut detail = failure_detail(&out);
                    let failed = std::collections::BTreeSet::from([name.clone()]);
                    if let Ok(found) = harness_module_failures(&path, &target, &failed, features)
                        && !found.is_empty()
                    {
                        detail
                            .push_str(&format!("\nharness module failures: {}", found.join("; ")));
                    }
                    return Ok(Err(format!("`cargo {}` failed:\n{detail}", args.join(" "))));
                }
                done.push_str(&format!(", {} passed ({name}, all features)", passed(&out)));
            }
            return Ok(Ok(done + &covered_note(&covered) + &note));
        }
        let mut detail = failure_detail(&out);
        match harness_module_failures(&path, &target, &failed_packages(&out), &[]) {
            Ok(found) if !found.is_empty() => {
                detail.push_str(&format!("\nharness module failures: {}", found.join("; ")));
            }
            Ok(_) => {}
            Err(e) => {
                detail.push_str(&format!("\nharness module attribution failed: {e}"));
            }
        }
        Ok(Err(detail))
    })();
    // Workspace artifacts built here look fresh to cargo in the candidate's checkout (same relative paths, newer than
    // its sources), but carry this checkout's `CARGO_MANIFEST_DIR`, which is about to be removed. Clean them so the
    // shared target only ever holds workspace builds from the candidate's own checkout.
    let target = answer_target(&worktree(repo, candidate)?);
    let (cleaned, out) = cargo(&path, &["clean", "--workspace"], Some(&target));
    git(&root, &["worktree", "remove", "--force", &p])?;
    if !cleaned {
        bail!(
            "cargo clean --workspace failed after the answer key:\n{}",
            failure_detail(&out)
        );
    }
    result
}

pub fn check(
    report: &mut Report,
    repo: &Path,
    (parent, candidate): (&str, &str),
    allowed: &[String],
    kept: &[String],
) {
    match suite(repo, candidate) {
        Ok(Ok(d)) => report.add("tests", Status::Pass, &d),
        Ok(Err(d)) => report.add("tests", Status::Fail, &d),
        Err(e) => report.add("tests", Status::Fail, &format!("{e:#}")),
    }
    match answer_key_keeping(repo, parent, candidate, allowed, kept) {
        Ok(Ok(d)) => report.add("answer_key", Status::Pass, &d),
        Ok(Err(d)) => report.add("answer_key", Status::Fail, &d),
        Err(e) => report.add("answer_key", Status::Fail, &format!("{e:#}")),
    }
}
