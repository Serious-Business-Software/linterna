use crate::gate::git::git;
use crate::gate::report::{Report, Status};
use anyhow::{Context, Result};
use std::path::Path;

pub const MAX_LINES: u32 = 300;

/// Under `crates/<name>/tests/` or `xtask/tests/` (case-sensitive: a `Tests` directory is source).
fn is_test_path(path: &str) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    parts[0] == "xtask" && parts.get(1) == Some(&"tests")
        || parts[0] == "crates" && parts.get(2) == Some(&"tests")
}

/// Added plus removed lines of every changed `.rs` and `.wgsl` file (any case, any directory) that is not a test file.
pub fn changed_source_lines(repo: &Path, parent: &str, candidate: &str) -> Result<u32> {
    let args = "diff --numstat --text --no-ext-diff --no-textconv --no-renames";
    let mut args: Vec<&str> = args.split(' ').collect();
    args.extend([parent, candidate]);
    let stat = git(repo, &args)?;
    let mut total = 0;
    for row in stat.lines() {
        let cols: Vec<&str> = row.splitn(3, '\t').collect();
        let path = cols.get(2).copied().unwrap_or("");
        let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
        if !matches!(ext.as_str(), "rs" | "wgsl") || is_test_path(path) {
            continue;
        }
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
