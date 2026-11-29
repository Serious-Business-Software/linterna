use crate::gate::git::{git, git_bytes, worktree};
use crate::gate::report::{Report, Status};
use anyhow::{Result, bail};
use std::path::Path;
use std::process::Command;

const MISSING: [&str; 7] = [
    "E0425", "E0433", "E0412", "E0432", "E0599", "E0560", "E0609",
];

#[derive(Debug, PartialEq, Eq)]
pub enum RedResult {
    Assertion,
    MissingSymbols,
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
    let known = |c: &String| MISSING.contains(&c.as_str());
    if !codes.is_empty() && codes.iter().all(known) {
        RedResult::MissingSymbols
    } else {
        RedResult::OtherCompileError(codes.into_iter().filter(|c| !known(c)).collect())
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

/// Runs cargo in `dir` (optionally with its own target directory); returns success and combined output.
pub(crate) fn cargo(dir: &Path, args: &[&str], target: Option<&Path>) -> (bool, String) {
    let mut cmd = Command::new("cargo");
    cmd.current_dir(dir)
        .args(args)
        .env("ENGINE_GATE_RUNNING", "1");
    if let Some(t) = target {
        cmd.env("CARGO_TARGET_DIR", t);
    }
    match cmd.output() {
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

fn red_then_green(repo: &Path, parent: &str, candidate: &str, f: &TestFile) -> Result<String> {
    let (pw, cw) = (worktree(repo, parent)?, worktree(repo, candidate)?);
    let name = package_name(&cw, &f.krate)?;
    let args = ["test", "-p", &name, "--test", &f.stem];
    let manifest = if f.krate == "xtask" {
        "xtask".to_string()
    } else {
        format!("crates/{}", f.krate)
    };
    let red = if pw.join(&manifest).join("Cargo.toml").exists() {
        let text = git_bytes(repo, &["show", &format!("{candidate}:{}", f.path)])?;
        std::fs::write(pw.join(&f.path), text)?;
        let (ok, out) = cargo(&pw, &args, None);
        // Put the parent worktree back exactly as it was.
        let restored = if f.status == "A" {
            std::fs::remove_file(pw.join(&f.path)).map_err(Into::into)
        } else {
            git(&pw, &["checkout", "--", &f.path]).map(|_| ())
        };
        restored?;
        classify_parent_run(&out, ok)
    } else {
        RedResult::MissingSymbols
    };
    match red {
        RedResult::Assertion | RedResult::MissingSymbols => {}
        other => bail!(
            "{}: expected an assertion failure or missing symbols on the parent, got {other:?}",
            f.path
        ),
    }
    let (ok, out) = cargo(&cw, &args, None);
    if !ok {
        bail!(
            "{}: fails on the candidate:\n{}",
            f.path,
            out.lines().rev().take(15).collect::<Vec<_>>().join("\n")
        );
    }
    Ok(format!("{} ({red:?})", f.path))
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
    let files = match listing {
        Ok(raw) => changed_test_files(&String::from_utf8_lossy(&raw)),
        Err(e) => return report.add("red_green", Status::Fail, &format!("{e:#}")),
    };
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
    for f in &files {
        match red_then_green(repo, parent, candidate, f) {
            Ok(line) => done.push(line),
            Err(e) => return report.add("red_green", Status::Fail, &format!("{e:#}")),
        }
    }
    report.add(
        "red_green",
        Status::Pass,
        &format!("red on parent, green on candidate: {}", done.join(", ")),
    );
}
