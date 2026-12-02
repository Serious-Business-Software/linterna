use crate::gate::git::git_bytes;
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

/// A `.rs` or `.wgsl` file (any case, any directory) that is not a test file.
fn is_source(path: &str) -> bool {
    let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    matches!(ext.as_str(), "rs" | "wgsl") && !is_test_path(path)
}

/// Line count of `path` at `rev`, as numstat counts them (a last line without a newline counts).
fn file_lines(repo: &Path, rev: &str, path: &str) -> Result<u32> {
    let blob = git_bytes(repo, &["cat-file", "blob", &format!("{rev}:{path}")])?;
    let newlines = blob.iter().filter(|b| **b == b'\n').count();
    Ok((newlines + usize::from(blob.last().is_some_and(|b| *b != b'\n'))) as u32)
}

/// Added plus removed lines of every changed source file. A move between two source paths counts its edits; a move
/// where only one side is source counts that side in full, so moving into or out of a test directory hides nothing.
pub fn changed_source_lines(repo: &Path, parent: &str, candidate: &str) -> Result<u32> {
    let args = "diff --numstat -z -M --text --no-ext-diff --no-textconv";
    let mut args: Vec<&str> = args.split(' ').collect();
    args.extend([parent, candidate]);
    let stat = String::from_utf8(git_bytes(repo, &args)?).context("diff paths are not UTF-8")?;
    let mut fields = stat.split('\0');
    let mut total = 0;
    while let Some(row) = fields.next().filter(|r| !r.is_empty()) {
        let cols: Vec<&str> = row.splitn(3, '\t').collect();
        let count = |i: usize| {
            cols.get(i)
                .and_then(|c| c.parse::<u32>().ok())
                .with_context(|| format!("cannot count lines in: {row}"))
        };
        let path = cols.get(2).copied().unwrap_or("");
        if !path.is_empty() {
            total += if is_source(path) {
                count(0)? + count(1)?
            } else {
                0
            };
            continue;
        }
        let from = fields.next().context("rename row without a source path")?;
        let to = fields.next().context("rename row without a target path")?;
        total += match (is_source(from), is_source(to)) {
            (true, true) => count(0)? + count(1)?,
            (true, false) => file_lines(repo, parent, from)?,
            (false, true) => file_lines(repo, candidate, to)?,
            (false, false) => 0,
        };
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
