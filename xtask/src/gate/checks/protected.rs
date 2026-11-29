use crate::gate::assertions::assertion_lines;
use crate::gate::git::git;
use anyhow::Result;
use std::path::Path;

fn is_test_file(path: &str) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    path.ends_with(".rs")
        && (path.starts_with("xtask/tests/")
            || (parts[0] == "crates" && parts.get(2) == Some(&"tests")))
}

/// Removed or edited lines of `path` that sit inside an assertion of the parent, or that mention one.
fn assertion_edits(repo: &Path, parent: &str, candidate: &str, path: &str) -> Result<Vec<String>> {
    let spans = assertion_lines(&git(repo, &["show", &format!("{parent}:{path}")])?);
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
            path,
        ],
    )?;
    let mut found = Vec::new();
    let mut old_line = 0;
    let mut in_hunks = false;
    for line in diff.lines() {
        if let Some(h) = line.strip_prefix("@@ -") {
            in_hunks = true;
            old_line = h
                .split([',', ' '])
                .next()
                .and_then(|n| n.parse().ok())
                .unwrap_or(0);
        } else if in_hunks && line.starts_with('-') {
            let text = line[1..].trim();
            if spans.contains(&old_line)
                || ["assert!", "assert_eq!", "assert_ne!", "panic!"]
                    .iter()
                    .any(|m| text.contains(m))
            {
                found.push(format!(
                    "{path}:{old_line}: assertion removed or edited: {}",
                    text.chars().take(120).collect::<String>()
                ));
            }
            old_line += 1;
        }
    }
    Ok(found)
}

/// One message per violation between `parent` and `candidate`.
pub fn protected_violations(repo: &Path, parent: &str, candidate: &str) -> Result<Vec<String>> {
    let names = git(
        repo,
        &["diff", "--name-status", "--no-renames", parent, candidate],
    )?;
    let baseline = git(repo, &["show", &format!("{parent}:docs/BASELINE.md")]).unwrap_or_default();
    let frozen = baseline
        .lines()
        .any(|l| l.trim().starts_with("xtask frozen at "));
    let mut found = Vec::new();
    for row in names.lines() {
        let (status, path) = row.split_once('\t').unwrap_or_default();
        let protected = ["scenarios/", "golden/"]
            .iter()
            .any(|p| path.starts_with(p))
            || path == "scorecard/baseline.json";
        if protected || (frozen && path.starts_with("xtask/")) {
            found.push(format!("{path}: protected path changed"));
        }
        if is_test_file(path) && status != "A" {
            found.extend(assertion_edits(repo, parent, candidate, path)?);
        }
    }
    Ok(found)
}

pub fn check(
    report: &mut crate::gate::report::Report,
    repo: &Path,
    parent: &str,
    candidate: &str,
    allow: bool,
) {
    use crate::gate::report::Status;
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
