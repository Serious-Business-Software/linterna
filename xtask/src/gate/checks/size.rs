use crate::gate::git::git;
use crate::gate::report::{Report, Status};
use anyhow::{Context, Result};
use std::path::Path;

pub const MAX_LINES: u32 = 300;

/// Added plus removed lines of non-test source between two commits: `crates/*/src/**`, `xtask/src/**` and `*.wgsl`.
pub fn changed_source_lines(repo: &Path, parent: &str, candidate: &str) -> Result<u32> {
    let mut args: Vec<&str> = "diff --numstat --text --no-ext-diff --no-textconv --no-renames"
        .split(' ')
        .collect();
    args.extend([
        parent,
        candidate,
        "--",
        ":(glob)crates/*/src/**",
        ":(glob)xtask/src/**",
        ":(glob)**/*.wgsl",
    ]);
    let stat = git(repo, &args)?;
    let mut total = 0;
    for row in stat.lines() {
        let cols: Vec<&str> = row.split('\t').collect();
        let count = |i: usize| {
            cols.get(i)
                .and_then(|c| c.parse::<u32>().ok())
                .with_context(|| format!("cannot count lines in: {row}"))
        };
        total += count(0)? + count(1)?;
    }
    Ok(total)
}

pub fn check(report: &mut Report, repo: &Path, parent: &str, candidate: &str) {
    match changed_source_lines(repo, parent, candidate) {
        Ok(n) if n <= MAX_LINES => report.add(
            "size",
            Status::Pass,
            &format!("{n} changed source lines (limit {MAX_LINES})"),
        ),
        Ok(n) => report.add(
            "size",
            Status::Fail,
            &format!("{n} changed source lines (limit {MAX_LINES}); split the step"),
        ),
        Err(e) => report.add("size", Status::Fail, &format!("{e:#}")),
    }
}
