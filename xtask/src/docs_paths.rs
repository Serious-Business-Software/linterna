//! Checks that every `linterna::...` path written in backticks resolves in the crate at the tag, with a compile probe.

use crate::docs::{Page, unique_temp};
use std::path::Path;
use std::process::Command;

/// `(page, line, path)` for every inline code span that is a `linterna::` path, without a trailing `()` or `!`.
fn paths_used(pages: &[Page]) -> Vec<(String, usize, String)> {
    let mut out = Vec::new();
    for p in pages {
        let mut fence: Option<bool> = None;
        for (i, l) in p.text.lines().enumerate() {
            if let Some(info) = l.trim_start().strip_prefix("```") {
                fence = match fence {
                    Some(_) => None,
                    None => Some(info.trim() == "rust,fragment"),
                };
            } else if fence == Some(true) {
                for path in fragment_paths(l) {
                    out.push((p.rel.clone(), i + 1, path));
                }
            } else if fence.is_none() {
                for span in l.split('`').skip(1).step_by(2) {
                    let s = span.trim_end_matches(['!', '(', ')']);
                    if is_path(s) {
                        out.push((p.rel.clone(), i + 1, s.to_string()));
                    }
                }
            }
        }
    }
    out
}

fn is_path(s: &str) -> bool {
    s.starts_with("linterna::")
        && s.split("::")
            .all(|seg| !seg.is_empty() && seg.chars().all(|c| c.is_alphanumeric() || c == '_'))
}

/// The `linterna::a::b` paths written in one line of code, cut at a brace group or anything else that is not a name.
fn fragment_paths(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = line;
    while let Some(at) = rest.find("linterna::") {
        let tail = &rest[at..];
        let end = tail
            .find(|c: char| !(c.is_alphanumeric() || c == '_' || c == ':'))
            .unwrap_or(tail.len());
        let path = tail[..end].trim_end_matches(':');
        if is_path(path) {
            out.push(path.to_string());
        }
        rest = &tail[end.max(1)..];
    }
    out
}

/// The 1-based lines of `src/lib.rs` that a `cargo check --message-format=short` run reports as errors; with
/// `resolution_only`, only the errors about names that do not exist.
fn failing_lines(dir: &Path, count: usize, resolution_only: bool) -> Vec<usize> {
    let out = Command::new("cargo")
        .args(["check", "--quiet", "--message-format=short"])
        .current_dir(dir)
        .env("CARGO_TARGET_DIR", dir.join("target"))
        .env_remove("RUSTFLAGS")
        .output();
    let Ok(run) = out else {
        return (1..=count).collect();
    };
    let ok = run.status.success();
    let text = String::from_utf8_lossy(&run.stderr).into_owned();
    let mut lines = Vec::new();
    let mut seen = false;
    for l in text.lines() {
        let Some(rest) = l.strip_prefix("src/lib.rs:") else {
            continue;
        };
        let Some(n) = rest.split(':').next().and_then(|n| n.parse().ok()) else {
            continue;
        };
        let name_error = ["E0432", "E0433", "E0425", "E0412", "E0599", "E0531"]
            .iter()
            .any(|c| l.contains(c));
        seen |= l.contains("error");
        if l.contains("error") && (name_error || !resolution_only) {
            lines.push(n);
        }
    }
    // A failure with no error on a probe line (a dependency that does not build) fails every path rather than none.
    if !ok && !seen {
        return (1..=count).collect();
    }
    lines
}

/// Writes a scratch crate depending on the tree's `linterna` whose `lib.rs` has one `lines` entry per line.
fn probe(tree: &Path, lines: &[String]) -> std::path::PathBuf {
    let dir = unique_temp("docs-paths-probe");
    std::fs::create_dir(&dir).unwrap();
    std::fs::create_dir(dir.join("src")).unwrap();
    let manifest = format!(
        "[package]\nname = \"docs_paths\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\n[dependencies]\nlinterna = {{ path = {:?} }}\n\n[workspace]\n",
        tree.join("crates/linterna").display().to_string()
    );
    std::fs::write(dir.join("Cargo.toml"), manifest).unwrap();
    std::fs::write(dir.join("src/lib.rs"), lines.join("\n") + "\n").unwrap();
    dir
}

/// Problems for each `linterna::` path in the pages that does not resolve. A path is tried as an import first, then
/// as an expression, which covers methods; only errors about missing names count, so a method of a generic type
/// that needs its parameters named still passes.
pub fn check_paths(pages: &[Page], tree: &Path) -> Vec<String> {
    let used = paths_used(pages);
    if used.is_empty() {
        return Vec::new();
    }
    let imports: Vec<String> = used
        .iter()
        .map(|(_, _, p)| format!("#[allow(unused_imports)] use {p} as _;"))
        .collect();
    let dir = probe(tree, &imports);
    let failed = failing_lines(&dir, used.len(), false);
    let _ = std::fs::remove_dir_all(&dir);
    let retry: Vec<&(String, usize, String)> =
        failed.iter().filter_map(|n| used.get(n - 1)).collect();
    if retry.is_empty() {
        return Vec::new();
    }
    let exprs: Vec<String> = retry
        .iter()
        .enumerate()
        .map(|(i, (_, _, p))| format!("#[allow(unused)] fn probe{i}() {{ let _ = {p}; }}"))
        .collect();
    let dir = probe(tree, &exprs);
    let bad = failing_lines(&dir, retry.len(), true);
    let _ = std::fs::remove_dir_all(&dir);
    bad.iter()
        .filter_map(|n| retry.get(n - 1))
        .map(|(rel, line, p)| format!("{rel}:{line}: `{p}` does not exist in the crate"))
        .collect()
}
