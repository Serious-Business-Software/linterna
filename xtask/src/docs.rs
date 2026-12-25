//! `cargo xtask docs`: checks on the docs source pages in `docs/site/`, the pages the website publishes per release.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// The page groups, in the order the site lists them.
pub const GROUPS: [&str; 9] = [
    "start",
    "concepts",
    "build",
    "3d",
    "agent",
    "platforms",
    "cloud",
    "reference",
    "release-notes",
];

/// A page: its path relative to the site folder (with `/`), and its text.
pub struct Page {
    pub rel: String,
    pub text: String,
}

/// Every `.md` page under `dir`, sorted by path.
pub fn read_pages(dir: &Path) -> Vec<Page> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<Page>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(base, &p, out);
            } else if p.extension().is_some_and(|x| x == "md") {
                let rel = p
                    .strip_prefix(base)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                let text = std::fs::read_to_string(&p).unwrap_or_default();
                out.push(Page { rel, text });
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort_by(|a, b| a.rel.cmp(&b.rel));
    out
}

/// Splits a page into its front matter pairs and the body, with the body's first line number (1-based).
fn split_front_matter(text: &str) -> Option<(BTreeMap<String, String>, Vec<&str>, usize)> {
    let mut lines = text.lines();
    if lines.next()? != "---" {
        return None;
    }
    let mut map = BTreeMap::new();
    let mut used = 1;
    for line in lines.by_ref() {
        used += 1;
        if line == "---" {
            let body: Vec<&str> = text.lines().skip(used).collect();
            return Some((map, body, used + 1));
        }
        let (k, v) = line.split_once(':')?;
        map.insert(k.trim().to_string(), v.trim().trim_matches('"').to_string());
    }
    None
}

/// The body's lines with fenced code blocks blanked out (`None` for a fenced line), keeping line numbers.
fn prose_lines<'a>(body: &[&'a str]) -> Vec<Option<&'a str>> {
    let mut in_fence = false;
    body.iter()
        .map(|l| {
            if l.trim_start().starts_with("```") {
                in_fence = !in_fence;
                None
            } else if in_fence {
                None
            } else {
                Some(*l)
            }
        })
        .collect()
}

/// The anchor Hugo gives a heading: lowercase, spaces to dashes, only letters, digits, `-` and `_`.
fn slug(heading: &str) -> String {
    heading
        .trim()
        .to_lowercase()
        .chars()
        .filter_map(|c| match c {
            ' ' => Some('-'),
            c if c.is_alphanumeric() || c == '-' || c == '_' => Some(c),
            _ => None,
        })
        .collect()
}

/// Every anchor a page defines, with Hugo's `-1`, `-2` suffixes for repeated headings.
fn anchors(body: &[&str]) -> BTreeSet<String> {
    let mut seen: BTreeMap<String, u32> = BTreeMap::new();
    let mut out = BTreeSet::new();
    for l in prose_lines(body).into_iter().flatten() {
        if let Some(h) = l.strip_prefix('#') {
            let s = slug(h.trim_start_matches('#'));
            let n = seen.entry(s.clone()).or_insert(0);
            out.insert(if *n == 0 { s } else { format!("{s}-{n}") });
            *n += 1;
        }
    }
    out
}

/// The targets of every `](target)` link in a line, skipping inline code.
fn link_targets(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (i, part) in line.split('`').enumerate() {
        if i % 2 == 1 {
            continue;
        }
        let mut rest = part;
        while let Some(at) = rest.find("](") {
            rest = &rest[at + 2..];
            if let Some(end) = rest.find(')') {
                out.push(rest[..end].to_string());
                rest = &rest[end..];
            }
        }
    }
    out
}

fn is_block_start(t: &str) -> bool {
    let digits = t.trim_start_matches(|c: char| c.is_ascii_digit());
    t.starts_with(['#', '|', '>', '<', '-', '*', '+'])
        || (digits.len() < t.len() && digits.starts_with(". "))
}

/// Style rules of the house: no em dashes, no emojis, no hard-wrapped paragraphs.
fn style(rel: &str, first_line: usize, body: &[&str], out: &mut Vec<String>) {
    let lines = prose_lines(body);
    for (i, l) in lines.iter().enumerate() {
        let Some(l) = l else { continue };
        let at = first_line + i;
        if l.contains('\u{2014}') {
            out.push(format!("{rel}:{at}: em dash"));
        }
        if l.chars()
            .any(|c| matches!(c as u32, 0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0xFE0F))
        {
            out.push(format!("{rel}:{at}: emoji"));
        }
        let t = l.trim_start();
        let next = lines.get(i + 1).copied().flatten().map(str::trim_start);
        if let Some(n) = next
            && !t.is_empty()
            && !t.starts_with(['#', '|', '>'])
            && !n.is_empty()
            && !is_block_start(n)
        {
            out.push(format!("{rel}:{at}: hard-wrapped paragraph"));
        }
    }
}

/// Front matter must carry `title`, an integer `weight`, a one-line `description` and the engine version.
fn front_matter(rel: &str, map: &BTreeMap<String, String>, version: &str, out: &mut Vec<String>) {
    for key in ["title", "description"] {
        if map.get(key).is_none_or(|v| v.is_empty()) {
            out.push(format!("{rel}: front matter needs `{key}`"));
        }
    }
    if map.get("weight").is_none_or(|v| v.parse::<i64>().is_err()) {
        out.push(format!("{rel}: front matter needs an integer `weight`"));
    }
    match map.get("engine_version") {
        Some(v) if v == version || v == "%%ENGINE_VERSION%%" => {}
        other => out.push(format!(
            "{rel}: engine_version is {other:?} but the engine is {version}"
        )),
    }
}

/// Checks every page of the docs source folder `dir` against the engine's workspace version. Returns one line per
/// problem; empty means the pages pass.
pub fn check_site(dir: &Path, version: &str) -> Vec<String> {
    let pages = read_pages(dir);
    let mut out = Vec::new();
    let mut parsed: BTreeMap<&str, (Vec<&str>, usize, BTreeSet<String>)> = BTreeMap::new();
    for p in &pages {
        if p.text.contains("TODO(url)") {
            out.push(format!("{}: TODO(url) is still in the page", p.rel));
        }
        for m in p.text.split("%%").skip(1).step_by(2) {
            if !crate::docs_snapshot::FACTS.contains(&m) {
                out.push(format!("{}: unknown version fact %%{m}%%", p.rel));
            }
        }
        let Some((map, body, first)) = split_front_matter(&p.text) else {
            out.push(format!("{}: missing or malformed front matter", p.rel));
            continue;
        };
        front_matter(&p.rel, &map, version, &mut out);
        style(&p.rel, first, &body, &mut out);
        let a = anchors(&body);
        parsed.insert(&p.rel, (body, first, a));
    }
    for (rel, (body, first, _)) in &parsed {
        for (i, l) in prose_lines(body).into_iter().enumerate() {
            for target in l.into_iter().flat_map(link_targets) {
                check_link(rel, first + i, &target, &parsed, &mut out);
            }
        }
        check_indexed(rel, &parsed, &mut out);
    }
    out
}

fn check_link(
    rel: &str,
    at: usize,
    target: &str,
    parsed: &BTreeMap<&str, (Vec<&str>, usize, BTreeSet<String>)>,
    out: &mut Vec<String>,
) {
    if target.contains("://") || target.starts_with("mailto:") {
        return;
    }
    let (path, anchor) = match target.split_once('#') {
        Some((p, a)) => (p, Some(a)),
        None => (target, None),
    };
    let dest: String = if path.is_empty() {
        rel.to_string()
    } else {
        let mut parts: Vec<&str> = rel.split('/').collect();
        parts.pop();
        for seg in path.split('/') {
            match seg {
                "." | "" => {}
                ".." => {
                    parts.pop();
                }
                s => parts.push(s),
            }
        }
        parts.join("/")
    };
    let Some((_, _, anchors)) = parsed.get(dest.as_str()) else {
        out.push(format!(
            "{rel}:{at}: link to {target} does not resolve to a page"
        ));
        return;
    };
    if let Some(a) = anchor
        && !anchors.contains(a)
    {
        out.push(format!("{rel}:{at}: link to {target} has no heading #{a}"));
    }
}

/// A group page must be linked from its group's `_index.md`, and a group index from the root `_index.md`.
fn check_indexed(
    rel: &str,
    parsed: &BTreeMap<&str, (Vec<&str>, usize, BTreeSet<String>)>,
    out: &mut Vec<String>,
) {
    let (index, name) = match rel.split_once('/') {
        None => return,
        Some((group, name)) if name.contains('/') => {
            out.push(format!(
                "{rel}: pages sit directly in a group folder ({group}/)"
            ));
            return;
        }
        Some((group, name)) => {
            if !GROUPS.contains(&group) {
                out.push(format!("{rel}: {group} is not a page group"));
            }
            if name == "_index.md" {
                ("_index.md".to_string(), format!("{group}/_index.md"))
            } else {
                (format!("{group}/_index.md"), name.to_string())
            }
        }
    };
    let linked = parsed.get(index.as_str()).is_some_and(|(body, _, _)| {
        body.iter()
            .flat_map(|l| link_targets(l))
            .any(|t| t.split('#').next() == Some(name.as_str()))
    });
    if !linked {
        out.push(format!("{rel}: not linked from {index}"));
    }
}

/// The workspace version in `root/Cargo.toml`.
pub fn workspace_version(root: &Path) -> anyhow::Result<String> {
    let text = std::fs::read_to_string(root.join("Cargo.toml"))?;
    let mut in_pkg = false;
    for l in text.lines() {
        if l.starts_with('[') {
            in_pkg = l.trim() == "[workspace.package]";
        } else if in_pkg && let Some(v) = l.strip_prefix("version") {
            return Ok(v
                .trim_start_matches([' ', '='])
                .trim()
                .trim_matches('"')
                .to_string());
        }
    }
    anyhow::bail!(
        "no [workspace.package] version in {}/Cargo.toml",
        root.display()
    )
}

/// A fresh path in the system temp folder, unique per call (the process id alone is shared by parallel tests).
pub fn unique_temp(what: &str) -> PathBuf {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let n = N.fetch_add(1, Ordering::SeqCst);
    std::env::temp_dir().join(format!("{what}-{}-{nanos}-{n}", std::process::id()))
}

/// A detached git worktree of `repo` at `rev`, in the temp folder, removed when dropped.
pub struct Scratch {
    pub path: PathBuf,
    repo: PathBuf,
}

impl Scratch {
    pub fn at(repo: &Path, rev: &str) -> anyhow::Result<Scratch> {
        let path = unique_temp("docs-tree");
        let st = std::process::Command::new("git")
            .current_dir(repo)
            .args(["worktree", "add", "--detach", "-q"])
            .arg(&path)
            .arg(rev)
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .status()?;
        anyhow::ensure!(
            st.success(),
            "git worktree add {rev} failed in {}",
            repo.display()
        );
        Ok(Scratch {
            path,
            repo: repo.to_path_buf(),
        })
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::process::Command::new("git")
            .current_dir(&self.repo)
            .args(["worktree", "remove", "--force"])
            .arg(&self.path)
            .status();
    }
}

/// `cargo xtask docs check`: checks the pages against the code of `repo` at `rev`, in a scratch worktree.
/// Prints the problems and the unchecked blocks, and returns whether there were no problems.
pub fn run_check(site: &Path, repo: &Path, rev: &str, quick: bool) -> anyhow::Result<bool> {
    let tree = Scratch::at(repo, rev)?;
    if quick {
        let problems = check_site(site, &workspace_version(&tree.path)?);
        problems.iter().for_each(|p| println!("{p}"));
        println!(
            "docs check (quick, pages only): {} problem(s)",
            problems.len()
        );
        return Ok(problems.is_empty());
    }
    check_tree(site, &tree.path, rev)
}

/// The checks of `run_check` against a tree that is already checked out (`rev` only names it in the report).
pub fn check_tree(site: &Path, tree: &Path, rev: &str) -> anyhow::Result<bool> {
    let version = workspace_version(tree)?;
    let mut problems = check_site(site, &version);
    let report = crate::docs_blocks::check_blocks(&read_pages(site), tree);
    problems.extend(report.problems);
    problems.extend(crate::docs_paths::check_paths(&read_pages(site), tree));
    let reference = crate::docs_reference::generate(tree, &version)?;
    problems.extend(crate::docs_reference::drift(site, &reference.pages));
    problems.extend(crate::docs_commands::check_commands(
        &read_pages(site),
        &reference.linterna,
        &reference.xtask,
    ));
    for p in &problems {
        println!("{p}");
    }
    for u in &report.unchecked {
        println!("unchecked: {u}");
    }
    println!(
        "docs check: {} problem(s), {} unchecked block(s), against {rev} (version {version})",
        problems.len(),
        report.unchecked.len()
    );
    if problems.is_empty() {
        crate::docs_cache::record_pass(site, tree);
    }
    Ok(problems.is_empty())
}

/// `cargo xtask docs reference`: writes the generated pages into `site` from the program at `rev`.
pub fn run_reference(site: &Path, repo: &Path, rev: &str) -> anyhow::Result<()> {
    let tree = Scratch::at(repo, rev)?;
    let version = workspace_version(&tree.path)?;
    for (rel, text) in crate::docs_reference::generate(&tree.path, &version)?.pages {
        let path = site.join(&rel);
        std::fs::create_dir_all(path.parent().unwrap())?;
        std::fs::write(&path, text)?;
        println!("wrote {}", path.display());
    }
    Ok(())
}
