use super::harness::{is_harness_path, mod_stem, path_stem};
use crate::gate::assertions::assertion_lines;
use crate::gate::git::{git, git_bytes};
use crate::gate::report::{Report, Status};
use anyhow::{Context, Result};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const MANIFEST_KEYS: [&str; 12] = [
    "test",
    "doctest",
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
pub(crate) const ATTRIBUTES: [&str; 7] = [
    "#[ignore",
    "#![ignore",
    "#[should_panic",
    "#[cfg(",
    "#![cfg(",
    "#[cfg_attr(",
    "#![cfg_attr(",
];

/// The text before each `=` outside a string (the last piece of a line is the final value, not a key), and whether the
/// line could not be classified with confidence: an unbalanced quote, a triple quote (multi-line strings span lines) or a `\u` escape before the last `=`.
/// Handles `"..."` with backslash escapes and `'...'` literals; a trailing `#` comment is ignored.
fn scan_line(text: &str) -> (Vec<&str>, bool) {
    let (mut pieces, mut start, mut open) = (Vec::new(), 0, None::<char>);
    let (mut unicode_at, mut last_eq) = (None, 0);
    let mut chars = text.char_indices();
    while let Some((i, c)) = chars.next() {
        match (open, c) {
            (Some('"'), '\\') if matches!(chars.next(), Some((_, 'u' | 'U'))) => {
                unicode_at = Some(i)
            }
            (Some(q), _) if c == q => open = None,
            (None, '"' | '\'') => open = Some(c),
            (None, '#') => break,
            (None, '=') => {
                pieces.push(&text[start..i]);
                (start, last_eq) = (i + 1, i);
            }
            _ => {}
        }
    }
    let multiline = text.contains("'''") || text.contains("\"\"\"");
    (
        pieces,
        multiline || open.is_some() || unicode_at.is_some_and(|u| u < last_eq),
    )
}

/// A table header or key written with quotes or escapes, which this line check cannot read. Fails closed.
fn obscure_key_line(text: &str) -> bool {
    let text = text.trim_start();
    let odd = |s: &str| s.contains(['"', '\\', '\'']);
    if text.starts_with('[') {
        // A literal-quoted segment is only understood after `[target.`, as in `[target.'cfg(unix)'.dependencies]`.
        let head = text.split('#').next().unwrap_or("");
        let target = head.replace([' ', '\t'], "").starts_with("[target.");
        return head.contains(['"', '\\']) || (!target && head.contains('\''));
    }
    let (pieces, unsure) = scan_line(text);
    let keys = pieces.into_iter();
    unsure
        || keys
            .map(|p| p.rsplit(['{', ',']).next().unwrap_or(""))
            .any(odd)
}

/// Paths in a `-z` tree listing that the filesystem could merge: any non-ASCII path (rejected outright, the disk's
/// equivalence is not known), two entries equal after ASCII lowercasing, or a file and a directory of the same name.
/// Every directory prefix is compared too.
fn case_collisions(tree: &[u8]) -> Vec<String> {
    let mut seen: BTreeMap<String, (String, bool)> = BTreeMap::new();
    let mut found = Vec::new();
    for raw in tree.split(|&b| b == 0).filter(|p| !p.is_empty()) {
        let path = String::from_utf8_lossy(raw).into_owned();
        if !raw.is_ascii() {
            found.push(format!(
                "{path}: non-ASCII path, cannot be checked for collisions"
            ));
            continue;
        }
        let parts: Vec<&str> = path.split('/').collect();
        for n in 1..=parts.len() {
            let (prefix, dir) = (parts[..n].join("/"), n < parts.len());
            let key = prefix.to_ascii_lowercase();
            let (first, was_dir) = seen.entry(key).or_insert_with(|| (prefix.clone(), dir));
            if *first != prefix || *was_dir != dir {
                found.push(format!(
                    "{path}: collides case-insensitively or as file versus directory with {first}"
                ));
            }
        }
    }
    found
}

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
    let (pieces, unsure) = scan_line(text);
    unsure
        || pieces.iter().any(|piece| {
            let key = piece.rsplit(['{', ',']).next().unwrap_or("");
            key.split(|c: char| c == '.' || c.is_whitespace())
                .any(|seg| MANIFEST_KEYS.contains(&seg.trim_matches(['"', '\''])))
        })
}

/// 1-based lines inside a multi-line array whose key is protected (`members = [` up to the closing `]`), and every
/// key line of a `[features]` table (dropping a feature from `default` silently disables tests that require it).
fn protected_array_lines(text: &str) -> BTreeSet<usize> {
    let (mut inside, mut open) = (feature_lines(text), false);
    for (i, line) in text.lines().enumerate() {
        let value = line.split_once('=').map_or("", |(_, v)| v);
        if open {
            inside.insert(i + 1);
            open = !line.contains(']');
        } else if !line.trim_start().starts_with('[') && manifest_key_line(line) {
            open = value.matches('[').count() > value.matches(']').count();
        }
    }
    inside
}

/// The quoted strings in `s`.
fn quoted(s: &str) -> Vec<String> {
    s.split('"').skip(1).step_by(2).map(String::from).collect()
}

/// 1-based lines of a `[features]` table that dropping would change what tests run: the header, every key line and every
/// line (continuations included) of `default` and of each feature it enables, directly or transitively.
fn feature_lines(text: &str) -> BTreeSet<usize> {
    let (mut lines, mut feats) = (
        BTreeSet::new(),
        Vec::<(String, usize, usize, Vec<String>)>::new(),
    );
    let (mut inside, mut open) = (false, false);
    for (i, line) in text.lines().enumerate() {
        let t = line.trim_start();
        if open {
            let last = feats.last_mut().expect("an open array has a feature");
            (last.2, last.3) = (i + 1, [last.3.clone(), quoted(line)].concat());
            open = !line.contains(']');
        } else if t.starts_with('[') {
            inside = t.replace([' ', '\t'], "").starts_with("[features]");
            if inside {
                lines.insert(i + 1);
            }
        } else if let (true, Some((name, value))) = (inside, t.split_once('=')) {
            lines.insert(i + 1);
            feats.push((
                name.trim().trim_matches('"').into(),
                i + 1,
                i + 1,
                quoted(value),
            ));
            open = value.matches('[').count() > value.matches(']').count();
        }
    }
    let mut on = BTreeSet::from(["default".to_string()]);
    while feats
        .iter()
        .any(|f| on.contains(&f.0) && f.3.iter().any(|e| on.insert(e.clone())))
    {}
    for (_, first, last, _) in feats.iter().filter(|f| on.contains(&f.0)) {
        lines.extend(*first..=*last);
    }
    lines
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
    let (tests, any_manifest) = (in_test_dir(path), is_manifest(path));
    let manifest = any_manifest && !added;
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
                && ATTRIBUTES
                    .iter()
                    // In a new file the allowlist decides about should_panic (it requires `expected`).
                    .filter(|a| !(added && **a == "#[should_panic"))
                    .any(|a| squeezed.contains(a));
            let keyword = manifest_key_line(text) || new_arrays.contains(&new_line);
            new_line += 1;
            if pure_add_inside && tests {
                found.push(format!(
                    "{path}:{old_line}: line added inside an assertion: {text}"
                ));
            } else if attribute || (manifest && keyword) || (any_manifest && obscure_key_line(text))
            {
                found.push(format!("{path}: forbidden line added: {text}"));
            }
        }
    }
    Ok(found)
}

/// The stems of top-level test files this commit adds (`A`) in the harness's crate.
fn added_test_stems(
    repo: &Path,
    parent: &str,
    candidate: &str,
    path: &str,
) -> Result<BTreeSet<String>> {
    let prefix = path
        .strip_suffix("suite/main.rs")
        .context("harness path has no tests directory")?;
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
    let text = String::from_utf8_lossy(&raw);
    let mut fields = text.split('\0');
    let mut stems = BTreeSet::new();
    while let (Some(status), Some(changed)) = (fields.next(), fields.next()) {
        let rest = changed.strip_prefix(prefix).unwrap_or("");
        if status == "A"
            && !rest.contains('/')
            && let Some(stem) = rest.strip_suffix(".rs")
        {
            stems.insert(stem.to_string());
        }
    }
    Ok(stems)
}

/// Why an edit to an existing harness is not the one allowed kind: any parent line removed or edited, or any added
/// line that is not an exact `#[path]`/`mod` pair for a top-level test file this commit adds.
fn harness_edit_violation(
    repo: &Path,
    parent: &str,
    candidate: &str,
    path: &str,
) -> Result<Option<String>> {
    let added_stems = added_test_stems(repo, parent, candidate, path)?;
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
    if diff.trim().is_empty() {
        return Ok(Some(format!(
            "{path}: listed as changed but its diff is empty, cannot be checked"
        )));
    }
    let mut added = Vec::new();
    let mut in_hunks = false;
    for line in diff.lines() {
        if line.starts_with("@@") {
            in_hunks = true;
        } else if in_hunks && line.starts_with('-') {
            return Ok(Some(format!(
                "{path}: harness lines may not be removed or edited: {}",
                line[1..].trim()
            )));
        } else if in_hunks && line.starts_with('+') {
            added.push(line[1..].strip_suffix('\r').unwrap_or(&line[1..]));
        }
    }
    let mut i = 0;
    while i < added.len() {
        let Some(pair) = added.get(i..i + 2) else {
            return Ok(Some(format!(
                "{path}: added harness lines do not form a complete pair"
            )));
        };
        let (path_line, mod_line) = (pair[0], pair[1]);
        let stem = path_stem(path_line);
        if stem.is_none()
            || stem != mod_stem(mod_line)
            || !stem.is_some_and(|s| added_stems.contains(s))
        {
            return Ok(Some(format!(
                "{path}: added line is not a pair for a test file this commit adds: {path_line} / {mod_line}"
            )));
        }
        i += 2;
    }
    Ok(None)
}

/// Rule for an existing test-dir `.rs` file: it must be byte-identical in the candidate, after CRLF to LF.
fn immutable_violation(
    repo: &Path,
    parent: &str,
    candidate: &str,
    path: &str,
    status: &str,
) -> Result<Option<String>> {
    let rule = "existing test files are immutable; add new tests in a new file, or fold the change into the unmerged commit that introduced the file, or a reviewer may authorize it with --allow-protected-edits";
    if status == "D" {
        return Ok(Some(format!("{path}: deleted or renamed; {rule}")));
    }
    let show = |rev: &str| git_bytes(repo, &["show", &format!("{rev}:{path}")]);
    // Raw bytes, CRLF to LF only: no lossy UTF-8 that could make two different files look equal.
    let lf = |b: Vec<u8>| {
        let crlf = |i: usize| b[i] == b'\r' && b.get(i + 1) == Some(&b'\n');
        (0..b.len())
            .filter(|&i| !crlf(i))
            .map(|i| b[i])
            .collect::<Vec<u8>>()
    };
    let (old, new) = (lf(show(parent)?), lf(show(candidate)?));
    Ok((old != new).then(|| format!("{path}: {rule}")))
}

/// One message per violation between `parent` and `candidate`.
pub fn protected_violations(repo: &Path, parent: &str, candidate: &str) -> Result<Vec<String>> {
    Ok(protected_findings(repo, parent, candidate)?
        .into_iter()
        .map(|f| f.1)
        .collect())
}

/// A violation and the path it is about; `None` for tree-wide findings (symlinks, colliding paths), which no reviewer
/// flag overrides.
pub type Finding = (Option<String>, String);

/// Every violation between `parent` and `candidate`, each with the changed path it is about.
pub fn protected_findings(repo: &Path, parent: &str, candidate: &str) -> Result<Vec<Finding>> {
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
        let why = "changed path list is not valid UTF-8, cannot be checked";
        return Ok(vec![(None, why.into())]);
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
    let tree = git_bytes(repo, &["ls-tree", "-r", "-z", candidate])?;
    let (mut found, mut paths) = (Vec::new(), Vec::new());
    for entry in tree.split(|&b| b == 0).filter(|e| !e.is_empty()) {
        let at = entry.iter().position(|&b| b == b'\t').unwrap_or(0);
        let path = &entry[at + 1..];
        if entry.starts_with(b"120000") {
            let name = String::from_utf8_lossy(path);
            found.push(format!("{name}: symlink in the candidate tree"));
        }
        paths.extend(path);
        paths.push(0);
    }
    found.extend(case_collisions(&paths));
    // Owner of each entry of `found`, filled in as each changed path's findings are complete.
    let (mut owners, mut current) = (Vec::new(), None::<String>);
    let mut fields = names.split('\0');
    while let (Some(status), Some(path)) = (fields.next(), fields.next()) {
        owners.resize(found.len(), current.replace(path.to_string()));
        let lower = path.to_ascii_lowercase();
        let protected = ["scenarios/", "golden/"]
            .iter()
            .any(|p| lower.starts_with(p))
            || lower == "scorecard/baseline.json"
            || lower == "xtask/gate.toml";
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
        let test_rs = in_test_dir(path) && lower.ends_with(".rs");
        let data = super::freeze::DATA.iter().any(|e| lower.ends_with(e));
        if in_test_dir(path) && !test_rs && !data && status != "D" {
            found.push(format!(
                "{path}: not a data file (only .rs tests and .json, .txt, .png, .wgsl or .csv data may sit in test directories)"
            ));
        }
        if is_harness_path(path) && !matches!(status, "A" | "D") {
            if let Some(why) = harness_edit_violation(repo, parent, candidate, path)? {
                found.push(why);
            }
            continue;
        }
        let immutable = match test_rs && status != "A" {
            true => immutable_violation(repo, parent, candidate, path, status)?,
            false => None,
        };
        if test_rs && status != "A" && immutable.is_none() {
            continue; // Only line endings changed.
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
            let before = found.len();
            found.extend(file_violations(
                repo,
                parent,
                candidate,
                path,
                &spans,
                status == "A",
            )?);
            if test_rs && status != "D" {
                let show = |rev: &str| git(repo, &["show", &format!("{rev}:{path}")]);
                let tests: Vec<String> = match status {
                    // A new harness in the exact F-68 grammar carries only `#[path]` lines, which the
                    // `harness` row checks file by file; any other content keeps the attribute rule.
                    "A" if super::harness::is_harness_path(path)
                        && super::harness::parse_harness(&show(candidate)?).is_ok() =>
                    {
                        Vec::new()
                    }
                    "A" => super::freeze::new_test_file_violations(path, &show(candidate)?),
                    _ => super::freeze::violations(&show(parent)?, &show(candidate)?),
                };
                let tests: Vec<String> =
                    tests.into_iter().map(|v| format!("{path}: {v}")).collect();
                // A file a line rule already reported gets the freeze findings appended to that message.
                match found.get_mut(before) {
                    Some(first) if !tests.is_empty() => {
                        first.push_str(&format!(" [also: {}]", tests.join("; ")))
                    }
                    _ => found.extend(tests),
                }
            }
            match (immutable, found.get_mut(before)) {
                (Some(rule), Some(first)) => first.push_str(&format!(" [also: {rule}]")),
                (Some(rule), None) => found.push(rule),
                (None, _) => {}
            }
        }
        // Every Rust file in the tree, wherever it lives (symlinks are rejected above).
        if lower.ends_with(".rs") && status != "D" {
            let show = |rev: &str| git(repo, &["show", &format!("{rev}:{path}")]);
            let old = if status == "A" {
                String::new()
            } else {
                show(parent)?
            };
            let macros = super::freeze::macro_violations(&old, &show(candidate)?);
            found.extend(macros.into_iter().map(|v| format!("{path}: {v}")));
        }
    }
    owners.resize(found.len(), current);
    Ok(owners.into_iter().zip(found).collect())
}

/// Reports `findings` under `check`: those whose own path a reviewer named exactly with `--allow-protected-edits <path>`
/// (and that `never` does not exclude) become a recorded pass; any other finding fails.
pub(crate) fn report_findings(
    report: &mut Report,
    check: &str,
    findings: Result<Vec<Finding>>,
    allowed: &[String],
    never: impl Fn(&str) -> bool,
    clean: &str,
) {
    let findings = match findings {
        Ok(f) => f,
        Err(e) => return report.add(check, Status::Fail, &format!("{e:#}")),
    };
    let overridable = |(owner, text): &Finding| {
        owner.as_ref().is_some_and(|o| allowed.contains(o)) && !never(text)
    };
    let (over, rest): (Vec<Finding>, Vec<Finding>) = findings.into_iter().partition(overridable);
    let join = |f: Vec<Finding>| f.into_iter().map(|f| f.1).collect::<Vec<_>>().join("; ");
    let over = match over.is_empty() {
        true => String::new(),
        false => format!("overridden by --allow-protected-edits: {}", join(over)),
    };
    match (rest.is_empty(), over.is_empty()) {
        (true, true) => report.add(check, Status::Pass, clean),
        (true, false) => report.add(check, Status::Pass, &over),
        _ => report.add(check, Status::Fail, [join(rest), over].join(" ").trim_end()),
    }
}

/// Protected findings; only those on paths a reviewer named exactly are overridden, and never one marked
/// `(no override)`.
pub fn check_allowing(
    report: &mut Report,
    repo: &Path,
    parent: &str,
    candidate: &str,
    allowed: &[String],
) {
    let findings = protected_findings(repo, parent, candidate);
    let clean = "no protected file or assertion changed";
    let never = |text: &str| text.contains(super::freeze::NEVER);
    report_findings(report, "protected", findings, allowed, never, clean);
}
