//! F-68: a crate may merge its integration tests into one binary. The opt-in is `tests/suite/main.rs`, whose only
//! content is one `#[path]`/`mod` pair per top-level `tests/*.rs` file, plus blank and `//` comment lines. The
//! manifest turns automatic test discovery off and declares exactly that one test target.

use super::static_checks::metadata;
use crate::gate::git::worktree;
use crate::gate::report::{Report, Status};
use anyhow::{Context, Result};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

pub const HARNESS: &str = "tests/suite/main.rs";

/// A path to a crate's harness, in the one shape the merged layout uses.
pub(crate) fn is_harness_path(path: &str) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    matches!(
        parts.as_slice(),
        ["crates", _, "tests", "suite", "main.rs"] | ["xtask", "tests", "suite", "main.rs"]
    )
}

pub struct Inspection {
    pub harnesses: usize,
    pub findings: Vec<String>,
}

fn ident(stem: &str) -> bool {
    let mut chars = stem.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

pub(crate) fn path_stem(line: &str) -> Option<&str> {
    let stem = line
        .strip_prefix("#[path = \"../")?
        .strip_suffix(".rs\"]")?;
    ident(stem).then_some(stem)
}

pub(crate) fn mod_stem(line: &str) -> Option<&str> {
    let stem = line.strip_prefix("mod ")?.strip_suffix(';')?;
    ident(stem).then_some(stem)
}

/// The modules a harness lists under the exact grammar; blank and `//` lines may appear between pairs.
pub fn parse_harness(text: &str) -> Result<Vec<String>, String> {
    let mut modules = Vec::new();
    let mut pending: Option<String> = None;
    for (i, raw) in text.lines().enumerate() {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("//") {
            continue;
        }
        if let Some(stem) = path_stem(line) {
            if let Some(open) = &pending {
                return Err(format!("line {}: `{stem}` before `mod {open};`", i + 1));
            }
            pending = Some(stem.to_string());
            continue;
        }
        if let Some(stem) = mod_stem(line) {
            match pending.take() {
                Some(want) if want == stem => modules.push(stem.to_string()),
                Some(want) => return Err(format!("line {}: `{want}` is not `{stem}`", i + 1)),
                None => return Err(format!("line {}: `mod {stem};` has no path", i + 1)),
            }
            continue;
        }
        return Err(format!("line {}: not a harness pair: {line}", i + 1));
    }
    match pending {
        Some(stem) => Err(format!("`{stem}` has no `mod {stem};` line")),
        None => Ok(modules),
    }
}

/// The stems of the crate's top-level `tests/*.rs` files, not nested support or suite files.
pub fn top_level_tests(root: &Path) -> Result<BTreeSet<String>> {
    let dir = root.join("tests");
    let entries = match std::fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeSet::new()),
        Err(e) => return Err(e).with_context(|| format!("reading {}", dir.display())),
    };
    let mut found = BTreeSet::new();
    for entry in entries {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_symlink() {
            anyhow::bail!("{}: symlinked test entry", entry.path().display());
        }
        if !kind.is_file() {
            continue;
        }
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .context("test file name is not UTF-8")?;
        if !ident(stem) {
            anyhow::bail!("{}: test stem is not a Rust identifier", path.display());
        }
        found.insert(stem.to_string());
    }
    Ok(found)
}

/// The module list of an existing harness, or `None` when there is none.
pub fn read_harness(root: &Path) -> Result<Option<Vec<String>>> {
    let path = root.join(HARNESS);
    let meta = match std::fs::symlink_metadata(&path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
    };
    if meta.file_type().is_symlink() || !meta.is_file() {
        anyhow::bail!("{}: harness is not a regular file", path.display());
    }
    let text = std::fs::read_to_string(&path)?;
    Ok(Some(
        parse_harness(&text).map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?,
    ))
}

/// Whether the manifest's `[package]` table plainly turns automatic test discovery off.
pub fn autotests_false(text: &str) -> bool {
    let mut package = false;
    for raw in text.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.starts_with('[') {
            package = line.replace([' ', '\t'], "") == "[package]";
            continue;
        }
        if !package {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.trim() == "autotests" && value.trim() == "false" {
            return true;
        }
    }
    false
}

fn test_target(target: &serde_json::Value) -> bool {
    target["kind"]
        .as_array()
        .is_some_and(|k| k.iter().any(|x| x == "test"))
}

fn target_rel(root: &Path, target: &serde_json::Value) -> Option<PathBuf> {
    let src = target["src_path"].as_str()?;
    Path::new(src)
        .strip_prefix(root)
        .ok()
        .map(Path::to_path_buf)
}

/// Every crates/* package plus xtask, as cargo reports it. Filesystem inspection follows each package's manifest, so
/// a moved or unusual manifest cannot change which directory is checked.
pub fn inspect(repo: &Path, candidate: &str) -> Result<Inspection> {
    let cw = worktree(repo, candidate)?;
    let meta = metadata(&cw)?;
    let packages = meta["packages"]
        .as_array()
        .context("no packages in metadata")?;
    let mut inspection = Inspection {
        harnesses: 0,
        findings: Vec::new(),
    };
    for package in packages {
        let name = package["name"].as_str().unwrap_or("?").to_string();
        let Some(manifest) = package["manifest_path"].as_str() else {
            inspection
                .findings
                .push(format!("package `{name}` has no manifest path"));
            continue;
        };
        let root = Path::new(manifest).parent().unwrap_or(Path::new(""));
        if !root.starts_with(&cw) {
            continue;
        }
        let top = match top_level_tests(root) {
            Ok(top) => top,
            Err(e) => {
                inspection.findings.push(format!("{e:#}"));
                continue;
            }
        };
        let harness = match read_harness(root) {
            Ok(harness) => harness,
            Err(e) => {
                inspection.findings.push(format!("{e:#}"));
                continue;
            }
        };
        let targets: Vec<&serde_json::Value> = package["targets"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|t| test_target(t))
            .collect();
        match harness {
            Some(modules) => {
                inspection.harnesses += 1;
                let binary = format!("{}_tests", name.replace('-', "_"));
                let mut seen = BTreeSet::new();
                for stem in &modules {
                    if !seen.insert(stem.clone()) {
                        inspection
                            .findings
                            .push(format!("{name}: harness lists `{stem}` more than once"));
                    }
                    if !top.contains(stem) {
                        inspection.findings.push(format!(
                            "{name}: harness lists `tests/{stem}.rs`, which does not exist"
                        ));
                    }
                }
                for stem in &top {
                    if !seen.contains(stem) {
                        inspection.findings.push(format!(
                            "{name}: `tests/{stem}.rs` is not listed in {HARNESS}"
                        ));
                    }
                }
                let one = targets.iter().any(|t| {
                    t["name"].as_str() == Some(&binary)
                        && target_rel(root, t).as_deref() == Some(Path::new(HARNESS))
                });
                if targets.len() != 1 || !one {
                    inspection.findings.push(format!(
                        "{name}: expected only test target `{binary}` at {HARNESS}, found {} test target(s)",
                        targets.len()
                    ));
                }
            }
            None if !top.is_empty() => {
                let manifest_text = std::fs::read_to_string(manifest).unwrap_or_default();
                if autotests_false(&manifest_text) {
                    inspection.findings.push(format!(
                        "{name}: has top-level test files but autotests = false and no {HARNESS}; those tests would never run"
                    ));
                }
                let covered: BTreeSet<String> = targets
                    .iter()
                    .filter_map(|t| target_rel(root, t))
                    .filter_map(|rel| {
                        let parts: Vec<_> = rel.iter().collect();
                        match parts.as_slice() {
                            [tests, file] if tests.to_str() == Some("tests") => file
                                .to_str()
                                .filter(|f| f.ends_with(".rs"))
                                .map(|f| f[..f.len() - 3].to_string()),
                            _ => None,
                        }
                    })
                    .collect();
                for stem in &top {
                    if !covered.contains(stem) {
                        inspection.findings.push(format!(
                            "{name}: `tests/{stem}.rs` has no test target (autotests = false without a harness?)"
                        ));
                    }
                }
            }
            None => {}
        }
    }
    Ok(inspection)
}

pub fn harness_violations(repo: &Path, candidate: &str) -> Result<Vec<String>> {
    Ok(inspect(repo, candidate)?.findings)
}

pub fn check(report: &mut Report, repo: &Path, candidate: &str) {
    match inspect(repo, candidate) {
        Ok(i) if i.findings.is_empty() && i.harnesses == 0 => {
            report.add("harness", Status::Pass, "no harness")
        }
        Ok(i) if i.findings.is_empty() => report.add(
            "harness",
            Status::Pass,
            &format!("{} harness crate(s) match the merged layout", i.harnesses),
        ),
        Ok(i) => report.add("harness", Status::Fail, &i.findings.join("; ")),
        Err(e) => report.add("harness", Status::Fail, &format!("{e:#}")),
    }
}
