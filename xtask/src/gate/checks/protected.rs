use crate::gate::assertions::assertion_lines;
use crate::gate::git::{git, git_bytes};
use crate::gate::report::{Report, Status};
use anyhow::{Context, Result};
use std::collections::BTreeSet;
use std::path::Path;

const MANIFEST_KEYS: [&str; 11] = [
    "test",
    "harness",
    "autotests",
    "autobenches",
    "bench",
    "members",
    "exclude",
    "default-members",
    "required-features",
    "build",
    "links",
];
const ATTRIBUTES: [&str; 7] = [
    "#[ignore",
    "#![ignore",
    "#[should_panic",
    "#[cfg(",
    "#![cfg(",
    "#[cfg_attr(",
    "#![cfg_attr(",
];

/// True for a manifest line that sets a protected key anywhere (`key =`, `lib.key =`, `{ key = .. }`) or is a
/// protected table header.
pub(crate) fn manifest_key_line(text: &str) -> bool {
    let text = text.trim_start();
    if text.starts_with('[') {
        let h: String = text.split_whitespace().collect();
        return [
            "[[test]]",
            "[[bench]]",
            "[lib]",
            "[profile.test",
            "[profile.bench",
        ]
        .iter()
        .any(|p| h.starts_with(p));
    }
    // Split at every `=` outside a quoted string; the last piece is the final value, not a key.
    let (mut pieces, mut start, mut quoted) = (Vec::new(), 0, false);
    for (i, c) in text.char_indices() {
        quoted ^= c == '"';
        if c == '=' && !quoted {
            pieces.push(&text[start..i]);
            start = i + 1;
        }
    }
    pieces.iter().any(|piece| {
        let key = piece.rsplit(['{', ',']).next().unwrap_or("");
        key.split(|c: char| c == '.' || c.is_whitespace())
            .any(|seg| MANIFEST_KEYS.contains(&seg.trim_matches(['"', '\''])))
    })
}

/// 1-based lines inside a multi-line array whose key is protected (`members = [` up to the closing `]`).
fn protected_array_lines(text: &str) -> BTreeSet<usize> {
    let (mut inside, mut open) = (BTreeSet::new(), false);
    for (i, line) in text.lines().enumerate() {
        if open {
            inside.insert(i + 1);
            open = !line.contains(']');
        } else if !line.trim_start().starts_with('[') && manifest_key_line(line) {
            let value = line.split_once('=').map_or("", |(_, v)| v);
            open = value.matches('[').count() > value.matches(']').count();
        }
    }
    inside
}

/// Files whose every change is a violation: toolchain pin, build scripts, cargo, deny, clippy and rustfmt config.
fn always_protected(path: &str) -> bool {
    let path = &path.to_ascii_lowercase();
    let names = "rust-toolchain rust-toolchain.toml build.rs deny.toml clippy.toml rustfmt.toml .rustfmt.toml .clippy.toml";
    names.split(' ').any(|n| path.rsplit('/').next() == Some(n))
        || path == "cargo.toml"
        || path.contains(".cargo/config")
}

fn in_test_dir(path: &str) -> bool {
    let path = &path.to_ascii_lowercase();
    let parts: Vec<&str> = path.split('/').collect();
    path.starts_with("xtask/tests/") || (parts[0] == "crates" && parts.get(2) == Some(&"tests"))
}

fn is_manifest(path: &str) -> bool {
    let path = &path.to_ascii_lowercase();
    let parts: Vec<&str> = path.split('/').collect();
    ["cargo.toml", ".cargo/config.toml", "xtask/cargo.toml"].contains(&path.as_str())
        || (parts.len() == 3 && parts[0] == "crates" && parts[2] == "cargo.toml")
}

/// Starting line and line count of one side of a hunk header part such as `12,3` (the count defaults to 1).
fn span(part: &str) -> (usize, usize) {
    let (start, count) = part.split_once(',').unwrap_or((part, "1"));
    (start.parse().unwrap_or(0), count.parse().unwrap_or(1))
}

/// Violations inside one changed file. `spans` are the parent's assertion lines (empty for a new file).
fn file_violations(
    repo: &Path,
    parent: &str,
    candidate: &str,
    path: &str,
    spans: &BTreeSet<usize>,
    added: bool,
) -> Result<Vec<String>> {
    let literal = format!(":(literal){path}");
    let diff = git(
        repo,
        &[
            "diff",
            "-U0",
            "--text",
            "--no-ext-diff",
            "--no-textconv",
            "--no-renames",
            parent,
            candidate,
            "--",
            &literal,
        ],
    )?;
    let (tests, manifest) = (in_test_dir(path), is_manifest(path) && !added);
    let mut found = Vec::new();
    if diff.trim().is_empty() {
        found.push(format!(
            "{path}: listed as changed but its diff is empty, cannot be checked"
        ));
    }
    let show = |rev: &str| git(repo, &["show", &format!("{rev}:{path}")]).unwrap_or_default();
    let (old_arrays, new_arrays) = if manifest {
        (
            protected_array_lines(&show(parent)),
            protected_array_lines(&show(candidate)),
        )
    } else {
        Default::default()
    };
    let (mut old_line, mut new_line, mut pure_add_inside) = (0, 0, false);
    let mut in_hunks = false;
    for line in diff.lines() {
        if let Some(header) = line.strip_prefix("@@ -") {
            in_hunks = true;
            let mut parts = header.split(' ');
            let (old_start, old_count) = span(parts.next().unwrap_or(""));
            old_line = old_start;
            new_line = span(parts.next().unwrap_or("").trim_start_matches('+')).0;
            // A pure insertion goes after old line `old_start`; it is inside an assertion when both neighbours are.
            pure_add_inside =
                old_count == 0 && spans.contains(&old_start) && spans.contains(&(old_start + 1));
        } else if in_hunks && line.starts_with('-') {
            let text = line[1..].trim();
            let keyword = manifest_key_line(text) || old_arrays.contains(&old_line);
            if tests || (manifest && keyword) {
                found.push(format!(
                    "{path}:{old_line}: line removed or edited: {}",
                    text.chars().take(120).collect::<String>()
                ));
            }
            old_line += 1;
        } else if in_hunks && line.starts_with('+') {
            let text = line[1..].trim();
            let squeezed: String = text.split_whitespace().collect();
            let attribute = path.to_ascii_lowercase().ends_with(".rs")
                && tests
                && ATTRIBUTES.iter().any(|a| squeezed.contains(a));
            let keyword = manifest_key_line(text) || new_arrays.contains(&new_line);
            new_line += 1;
            if pure_add_inside && tests {
                found.push(format!(
                    "{path}:{old_line}: line added inside an assertion: {text}"
                ));
            } else if attribute || (manifest && keyword) {
                found.push(format!("{path}: forbidden line added: {text}"));
            }
        }
    }
    Ok(found)
}

/// One message per violation between `parent` and `candidate`.
pub fn protected_violations(repo: &Path, parent: &str, candidate: &str) -> Result<Vec<String>> {
    let raw = git_bytes(
        repo,
        &[
            "diff",
            "--name-status",
            "-z",
            "--no-renames",
            parent,
            candidate,
        ],
    )?;
    let Ok(names) = String::from_utf8(raw) else {
        return Ok(vec![
            "changed path list is not valid UTF-8, cannot be checked".into(),
        ]);
    };
    // Absent is "not frozen"; any other git failure is an error (the check fails closed).
    let listed = git(
        repo,
        &["ls-tree", "--name-only", parent, "--", "docs/BASELINE.md"],
    )?;
    let baseline = if listed.trim().is_empty() {
        None
    } else {
        Some(git(repo, &["show", &format!("{parent}:docs/BASELINE.md")])?)
    };
    let frozen =
        baseline.is_some_and(|b| b.lines().any(|l| l.trim().starts_with("xtask frozen at ")));
    let mut found = Vec::new();
    let mut fields = names.split('\0');
    while let (Some(status), Some(path)) = (fields.next(), fields.next()) {
        let lower = path.to_ascii_lowercase();
        let protected = ["scenarios/", "golden/"]
            .iter()
            .any(|p| lower.starts_with(p))
            || lower == "scorecard/baseline.json";
        let guarded = protected || (frozen && lower.starts_with("xtask/"));
        if guarded {
            found.push(format!("{path}: protected path changed"));
        }
        let unusual = path
            .chars()
            .find(|c| !(c.is_ascii_alphanumeric() || "._/-".contains(*c)));
        if let (false, Some(c)) = (guarded, unusual) {
            found.push(format!(
                "{path}: path contains unusual character {c:?}, cannot be checked"
            ));
        }
        if lower == "docs/baseline.md" && !listed.trim().is_empty() {
            found.push(format!("{path}: baseline changed or deleted"));
        }
        if always_protected(path) {
            found.push(format!(
                "{path}: toolchain, build script or cargo config changed"
            ));
        }
        if in_test_dir(path) || is_manifest(path) {
            let spans = if status == "A" || !path.to_ascii_lowercase().ends_with(".rs") {
                BTreeSet::new()
            } else {
                assertion_lines(
                    &git(repo, &["show", &format!("{parent}:{path}")])
                        .with_context(|| format!("reading {path}"))?,
                )
            };
            found.extend(file_violations(
                repo,
                parent,
                candidate,
                path,
                &spans,
                status == "A",
            )?);
        }
    }
    Ok(found)
}

pub fn check(report: &mut Report, repo: &Path, parent: &str, candidate: &str, allow: bool) {
    match protected_violations(repo, parent, candidate) {
        Ok(v) if v.is_empty() => report.add(
            "protected",
            Status::Pass,
            "no protected file or assertion changed",
        ),
        Ok(v) if allow => report.add(
            "protected",
            Status::Pass,
            &format!("overridden by --allow-protected-edits: {}", v.join("; ")),
        ),
        Ok(v) => report.add("protected", Status::Fail, &v.join("; ")),
        Err(e) => report.add("protected", Status::Fail, &format!("{e:#}")),
    }
}
