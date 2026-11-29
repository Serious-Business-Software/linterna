use super::red_green::cargo;
use crate::gate::git::{git, worktree};
use crate::gate::report::{Report, Status};
use anyhow::Result;
use std::path::Path;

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
                tail(&out)
            )));
        }
        counts.push(passed(&out));
    }
    Ok(Ok(format!(
        "{} passed (debug), {} passed (release)",
        counts[0], counts[1]
    )))
}

fn is_test_path(p: &str) -> bool {
    let parts: Vec<&str> = p.split('/').collect();
    p.starts_with("xtask/tests/") || (parts[0] == "crates" && parts.get(2) == Some(&"tests"))
}

/// Candidate source with every test file replaced by the parent's version; every test must pass.
pub fn answer_key(repo: &Path, parent: &str, candidate: &str) -> Result<Result<String, String>> {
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
        let tests: Vec<&str> = listed.lines().filter(|l| is_test_path(l)).collect();
        if !tests.is_empty() {
            let mut args = vec!["checkout", parent, "--"];
            args.extend(&tests);
            git(&path, &args)?;
        }
        let target = worktree(repo, candidate)?.join("target/answer");
        let (ok, out) = cargo(&path, &["test", "--workspace"], Some(&target));
        Ok(if ok {
            Ok(format!(
                "{} passed against the parent's tests",
                passed(&out)
            ))
        } else {
            Err(tail(&out))
        })
    })();
    git(&root, &["worktree", "remove", "--force", &p])?;
    result
}

pub fn check(report: &mut Report, repo: &Path, parent: &str, candidate: &str) {
    match suite(repo, candidate) {
        Ok(Ok(d)) => report.add("tests", Status::Pass, &d),
        Ok(Err(d)) => report.add("tests", Status::Fail, &d),
        Err(e) => report.add("tests", Status::Fail, &format!("{e:#}")),
    }
    match answer_key(repo, parent, candidate) {
        Ok(Ok(d)) => report.add("answer_key", Status::Pass, &d),
        Ok(Err(d)) => report.add("answer_key", Status::Fail, &d),
        Err(e) => report.add("answer_key", Status::Fail, &format!("{e:#}")),
    }
}
