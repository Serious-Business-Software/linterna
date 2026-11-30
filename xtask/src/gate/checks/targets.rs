//! What cargo itself builds: parent targets must survive unweakened and nothing new may hide.
use super::protected::{Finding, manifest_key_line, report_findings};
use super::static_checks::metadata;
use crate::gate::git::{git, worktree};
use crate::gate::report::Report;
use anyhow::{Context, Result};
use std::collections::BTreeMap;
use std::path::Path;

struct Spec {
    rel: String,
    /// The package manifest, relative to the workspace root.
    manifest: String,
    test: bool,
    doctest: bool,
    edition: String,
}

struct Tree {
    targets: BTreeMap<String, Spec>,
    /// Package name to its manifest path relative to the workspace root.
    packages: BTreeMap<String, String>,
    bad: Vec<Finding>,
}

pub fn has_dot_components(path: &Path) -> bool {
    let text = path.to_string_lossy(); // `components()` would hide interior `.` segments
    text.split(['/', '\\']).any(|seg| seg == "." || seg == "..")
}

/// Why a target's source path cannot be trusted, if so: dot components, outside the workspace, or a symlink anywhere from the workspace root down.
fn path_problem(root: &Path, src: &Path) -> Option<&'static str> {
    if has_dot_components(src) {
        return Some("has . or .. components");
    }
    let Ok(rel) = src.strip_prefix(root) else {
        return Some("is outside the workspace");
    };
    let mut here = root.to_path_buf();
    for part in rel.components() {
        here.push(part);
        if here.symlink_metadata().is_ok_and(|m| m.is_symlink()) {
            return Some("goes through a symlink");
        }
    }
    None
}

fn read(root: &Path) -> Result<Tree> {
    let meta = metadata(root)?;
    let ws = Path::new(meta["workspace_root"].as_str().unwrap_or(""));
    let packages = meta["packages"].as_array().context("no packages")?;
    let mut tree = Tree {
        targets: BTreeMap::new(),
        packages: BTreeMap::new(),
        bad: Vec::new(),
    };
    for package in packages {
        let name = package["name"].as_str().unwrap_or("?").to_string();
        let manifest = Path::new(package["manifest_path"].as_str().unwrap_or(""));
        let dir = manifest.parent();
        let rel_manifest: String = manifest
            .strip_prefix(ws)
            .unwrap_or(manifest)
            .to_string_lossy()
            .into();
        for dep in package["dependencies"].as_array().into_iter().flatten() {
            if name == "fixed" && dep["kind"].as_str() != Some("dev") {
                let why = format!(
                    "`fixed` has a dependency on `{}`; it may have none",
                    dep["name"].as_str().unwrap_or("?")
                );
                tree.bad.push((Some(rel_manifest.clone()), why));
            }
        }
        for t in package["targets"].as_array().into_iter().flatten() {
            let kind = t["kind"][0].as_str().unwrap_or("?");
            let src = Path::new(t["src_path"].as_str().unwrap_or(""));
            let key = format!("{name}:{kind}:{}", t["name"].as_str().unwrap_or("?"));
            if let Some(why) = path_problem(ws, src) {
                let why = format!("target {key} path {} {why}", src.display());
                tree.bad.push((None, why));
            }
            if t["required-features"].as_array().map_or(0, Vec::len) > 0 {
                let why = format!("target {key} required-features are not allowed");
                tree.bad.push((None, why));
            }
            let rel = dir.and_then(|d| src.strip_prefix(d).ok()).unwrap_or(src);
            let spec = Spec {
                rel: rel.to_string_lossy().into(),
                manifest: rel_manifest.clone(),
                test: t["test"].as_bool().unwrap_or(false),
                doctest: t["doctest"].as_bool().unwrap_or(false),
                edition: t["edition"].as_str().unwrap_or("").into(),
            };
            tree.targets.insert(key, spec);
        }
        tree.packages.insert(name, rel_manifest);
    }
    Ok(tree)
}

/// Where a target of this kind must live; `None` for a build script or a proc-macro, which run code at build time and may
/// never be new.
fn home(key: &str) -> Option<&'static str> {
    let kind = key.split(':').nth(1).unwrap_or("");
    let dirs = [
        ("test", "tests/"),
        ("example", "examples/"),
        ("bench", "benches/"),
    ];
    let found = dirs.iter().find(|d| d.0 == kind).map(|d| d.1);
    (!["custom-build", "proc-macro"].contains(&kind)).then_some(found.unwrap_or("src/"))
}

/// Every violation; `members` are crate names allowed to be new, each only at `crates/<name>/Cargo.toml`.
pub fn target_violations(
    repo: &Path,
    parent: &str,
    candidate: &str,
    members: &[String],
) -> Result<Vec<String>> {
    let found = target_findings(repo, parent, candidate, members)?;
    Ok(found.into_iter().map(|f| f.1).collect())
}

/// Every violation with the manifest of the package it is about; `None` (never overridden) for build-time targets,
/// untrustworthy target paths, required-features and new workspace members.
pub fn target_findings(
    repo: &Path,
    parent: &str,
    candidate: &str,
    members: &[String],
) -> Result<Vec<Finding>> {
    let old = read(&worktree(repo, parent)?)?;
    let new = read(&worktree(repo, candidate)?)?;
    let mut found: Vec<Finding> = Vec::new();
    // A package whose manifest moved is never overridden, under either path.
    let mut moved = Vec::new();
    for (name, was) in &old.packages {
        if let Some(now) = new.packages.get(name).filter(|now| *now != was) {
            let why = format!("package manifest moved: `{name}` from {was} to {now}");
            found.push((None, why));
            moved.extend([was.clone(), now.clone()]);
        }
    }
    for (key, was) in &old.targets {
        let Some(now) = new.targets.get(key) else {
            found.push((
                Some(was.manifest.clone()),
                format!("target {key} ({}) no longer exists", was.rel),
            ));
            continue;
        };
        let weaker = [
            (now.rel != was.rel).then(|| format!("moved from {} to {}", was.rel, now.rel)),
            (was.test && !now.test).then(|| "no longer runs its unit tests".into()),
            (was.doctest && !now.doctest).then(|| "no longer runs its doctests".into()),
            (now.edition != was.edition).then(|| format!("edition changed to {}", now.edition)),
        ];
        found.extend(
            weaker
                .into_iter()
                .flatten()
                .map(|w| (Some(was.manifest.clone()), format!("target {key} {w}"))),
        );
    }
    for (key, Spec { rel, manifest, .. }) in new
        .targets
        .iter()
        .filter(|(k, _)| !old.targets.contains_key(*k))
    {
        match home(key) {
            None => found.push((
                None,
                format!("new build-time target {key} ({rel}) runs code at build time"),
            )),
            Some(dir) if !rel.starts_with(dir) => found.push((
                Some(manifest.clone()),
                format!("target {key} is {rel}, not under {dir}"),
            )),
            _ => {}
        }
    }
    found.extend(new.bad);
    let added: Vec<(&String, &String)> = new
        .packages
        .iter()
        .filter(|(n, _)| !old.packages.contains_key(*n))
        .collect();
    for (name, rel) in &added {
        let allowed = members.contains(name) && **rel == format!("crates/{name}/Cargo.toml");
        if !allowed {
            found.push((
                None,
                format!("new workspace member `{name}` ({rel}) needs --allow-new-member {name}"),
            ));
            continue;
        }
        // The new manifest gets the protected-key rules too: no test, harness, autotests, build or links keys.
        let text = git(repo, &["show", &format!("{candidate}:{rel}")])?;
        for line in text.lines().filter(|l| manifest_key_line(l)) {
            found.push((
                None,
                format!(
                    "new workspace member `{name}`: manifest line `{}` sets a protected key",
                    line.trim()
                ),
            ));
        }
    }
    for name in members.iter().filter(|m| !added.iter().any(|a| a.0 == *m)) {
        found.push((
            None,
            format!("new workspace member flag `{name}`: that crate is not new in this commit"),
        ));
    }
    for finding in found.iter_mut() {
        if finding.0.as_ref().is_some_and(|m| moved.contains(m)) {
            finding.0 = None;
        }
    }
    Ok(found)
}

/// Target findings on a package whose manifest a reviewer named exactly with `--allow-protected-edits <path>` are
/// overridden; build-time targets, untrustworthy paths, required-features and new members never are.
pub fn check_allowing(
    report: &mut Report,
    repo: &Path,
    parent: &str,
    candidate: &str,
    allowed: &[String],
    members: &[String],
) {
    let findings = target_findings(repo, parent, candidate, members);
    let clean = "every parent target is unchanged";
    report_findings(report, "targets", findings, allowed, |_| false, clean);
}
