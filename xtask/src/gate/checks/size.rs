use crate::gate::git::git_bytes;
use crate::gate::report::{Report, Status};
use anyhow::{Context, Result};
use std::collections::BTreeMap;
use std::path::Path;

/// The limit for engine source lines in one step.
pub const MAX_LINES: u32 = 300;
/// The limit for all source lines in one step, when the lines beyond [`MAX_LINES`] are game code.
pub const MAX_GAME_LINES: u32 = 600;

/// Changed source lines split by kind. Game lines count what was added only: removing game code is free.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SourceLines {
    pub engine: u32,
    pub game: u32,
}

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

/// One changed source file: the paths it lives at (two for a move), and its added and removed lines.
struct Row {
    paths: Vec<String>,
    added: u32,
    removed: u32,
}

/// Every changed source file. A move between two source paths counts its edits; a move where only one side is
/// source counts that side in full (as added lines), so moving into or out of a test directory hides nothing.
fn source_rows(repo: &Path, parent: &str, candidate: &str) -> Result<Vec<Row>> {
    let args = "diff --numstat -z -M --text --no-ext-diff --no-textconv";
    let mut args: Vec<&str> = args.split(' ').collect();
    args.extend([parent, candidate]);
    let stat = String::from_utf8(git_bytes(repo, &args)?).context("diff paths are not UTF-8")?;
    let mut fields = stat.split('\0');
    let mut rows = Vec::new();
    while let Some(row) = fields.next().filter(|r| !r.is_empty()) {
        let cols: Vec<&str> = row.splitn(3, '\t').collect();
        let count = |i: usize| {
            cols.get(i)
                .and_then(|c| c.parse::<u32>().ok())
                .with_context(|| format!("cannot count lines in: {row}"))
        };
        let path = cols.get(2).copied().unwrap_or("");
        if !path.is_empty() {
            if is_source(path) {
                let (added, removed) = (count(0)?, count(1)?);
                rows.push(Row {
                    paths: vec![path.into()],
                    added,
                    removed,
                });
            }
            continue;
        }
        let from = fields.next().context("rename row without a source path")?;
        let to = fields.next().context("rename row without a target path")?;
        let (paths, added, removed) = match (is_source(from), is_source(to)) {
            (true, true) => (vec![from.into(), to.into()], count(0)?, count(1)?),
            (true, false) => (vec![from.into()], file_lines(repo, parent, from)?, 0),
            (false, true) => (vec![to.into()], file_lines(repo, candidate, to)?, 0),
            (false, false) => continue,
        };
        rows.push(Row {
            paths,
            added,
            removed,
        });
    }
    Ok(rows)
}

/// Added plus removed lines of every changed source file (see [`source_rows`] for moves).
pub fn changed_source_lines(repo: &Path, parent: &str, candidate: &str) -> Result<u32> {
    Ok(source_rows(repo, parent, candidate)?
        .iter()
        .map(|r| r.added + r.removed)
        .sum())
}

/// The manifest of `crates/<name>` at `rev`, if it has one.
fn manifest(repo: &Path, rev: &str, name: &str) -> Option<String> {
    let blob = git_bytes(
        repo,
        &[
            "cat-file",
            "blob",
            &format!("{rev}:crates/{name}/Cargo.toml"),
        ],
    );
    blob.ok().and_then(|b| String::from_utf8(b).ok())
}

/// Whether a manifest lists `linterna` under `[dependencies]` (not dev or build dependencies). Engine crates cannot:
/// the facade depends on them, so the dependency would be a cycle.
fn depends_on_facade(manifest: &str) -> bool {
    let mut section = "";
    for line in manifest.lines().map(str::trim) {
        if line.starts_with('[') {
            section = line;
            if line == "[dependencies.linterna]" {
                return true;
            }
            continue;
        }
        let key = line.split(['=', '.', ' ']).next().unwrap_or("");
        if section == "[dependencies]" && key == "linterna" {
            return true;
        }
    }
    false
}

/// A game crate is `crates/<name>`, not the facade itself, whose manifest (at the parent, or at the candidate if the
/// step creates the crate, so a step cannot turn engine code into game code) depends on the `linterna` facade. Everything else is engine code.
fn is_game_path(
    repo: &Path,
    parent: &str,
    candidate: &str,
    path: &str,
    known: &mut BTreeMap<String, bool>,
) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    let (Some(&"crates"), Some(name), true) = (parts.first(), parts.get(1), parts.len() > 2) else {
        return false;
    };
    if *name == "linterna" {
        return false;
    }
    *known.entry((*name).to_string()).or_insert_with(|| {
        manifest(repo, parent, name)
            .or_else(|| manifest(repo, candidate, name))
            .is_some_and(|m| depends_on_facade(&m))
    })
}

/// Changed source lines split into engine and game lines. A move counts as game only when both sides are game code.
pub fn source_lines_by_kind(repo: &Path, parent: &str, candidate: &str) -> Result<SourceLines> {
    let mut known = BTreeMap::new();
    let mut lines = SourceLines::default();
    for row in source_rows(repo, parent, candidate)? {
        let game = row
            .paths
            .iter()
            .all(|p| is_game_path(repo, parent, candidate, p, &mut known));
        if game {
            lines.game += row.added;
        } else {
            lines.engine += row.added + row.removed;
        }
    }
    Ok(lines)
}

pub fn check(report: &mut Report, repo: &Path, parent: &str, candidate: &str) {
    check_with(report, repo, parent, candidate, None);
}

/// Like [`check`], with the reviewer override `--allow-large-step <reason>`: a step over the limits passes and the
/// report keeps both the counts and the reason. It is meant for one squashed commit that gates a whole lane whose
/// own commits each stayed within the limits. An empty reason does not count.
pub fn check_with(
    report: &mut Report,
    repo: &Path,
    parent: &str,
    candidate: &str,
    allow_large: Option<&str>,
) {
    let allow_large = allow_large.map(str::trim).filter(|why| !why.is_empty());
    match source_lines_by_kind(repo, parent, candidate) {
        Ok(SourceLines { engine, game }) => {
            let total = engine + game;
            let detail = format!(
                "{engine} changed engine source lines (limit {MAX_LINES}), {total} with game lines (limit {MAX_GAME_LINES})"
            );
            if engine <= MAX_LINES && total <= MAX_GAME_LINES {
                report.add("size", Status::Pass, &detail);
            } else if let Some(why) = allow_large {
                let msg = format!("{detail}; over the limit, allowed by --allow-large-step: {why}");
                report.add("size", Status::Pass, &msg);
            } else {
                report.add("size", Status::Fail, &format!("{detail}; split the step"));
            }
        }
        Err(e) => report.add("size", Status::Fail, &format!("{e:#}")),
    }
}
