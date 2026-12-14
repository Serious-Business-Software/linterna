//! The features the gate turns on beyond a crate's defaults, so a test behind a non-default feature runs (GF).

use anyhow::{Context, Result};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;

/// `(package, feature)` pairs that cannot build on the Linux gate (a feature for another platform only). Each entry
/// is added in a reviewed gate step with a comment saying why; the crate's default and minimal builds still run.
pub const NOT_ON_LINUX: &[(&str, &str)] = &[];

/// Every feature one package of `cargo metadata --no-deps` declares except `default`, minus `skip` and any feature
/// that names a skipped one (directly or through others), sorted: what the gate turns on so every test of the
/// package compiles. Turning a default feature on again is harmless, so no closure over `default` is needed.
pub fn extra_features(package: &Value, skip: &[(&str, &str)]) -> Vec<String> {
    let name = package["name"].as_str().unwrap_or("");
    let Some(table) = package["features"].as_object() else {
        return Vec::new();
    };
    let mut skipped: BTreeSet<&str> = table
        .keys()
        .map(String::as_str)
        .filter(|f| skip.contains(&(name, *f)))
        .collect();
    loop {
        let more: Vec<&str> = table
            .iter()
            .filter(|(f, _)| !skipped.contains(f.as_str()))
            .filter(|(_, entries)| {
                let names = entries
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str);
                names.into_iter().any(|e| skipped.contains(e))
            })
            .map(|(f, _)| f.as_str())
            .collect();
        if more.is_empty() {
            break;
        }
        skipped.extend(more);
    }
    table
        .keys()
        .filter(|f| *f != "default" && !skipped.contains(f.as_str()))
        .cloned()
        .collect()
}

/// [`extra_features`] of the workspace member `name` in `root`, with [`NOT_ON_LINUX`] skipped. An error when the
/// metadata cannot be read or names no such member, so a check fails closed.
pub fn package_extras(root: &Path, name: &str) -> Result<Vec<String>> {
    let meta = crate::gate::checks::static_checks::metadata(root)?;
    let packages = meta["packages"]
        .as_array()
        .context("no packages in metadata")?;
    let package = packages
        .iter()
        .find(|p| p["name"] == name)
        .with_context(|| format!("no workspace member named {name}"))?;
    Ok(extra_features(package, NOT_ON_LINUX))
}

/// The features every build context of a package has on, from the lines `cargo tree -i <pkg> --depth 0 -f "{f}"`
/// prints (one per context: a crate used as a build or proc-macro dependency is resolved separately). `None` when
/// there is no line or a line is not a feature list, so a caller treats every extra as uncovered.
pub fn covered_from_tree(output: &str) -> Option<BTreeSet<String>> {
    // An empty line is a context with no features on.
    let mut lines = output.lines().map(str::trim);
    let parse = |line: &str| -> Option<BTreeSet<String>> {
        if line.is_empty() {
            return Some(BTreeSet::new());
        }
        let ok = |f: &str| {
            !f.is_empty()
                && f.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "_-+.".contains(c))
        };
        let features: Vec<&str> = line.split(',').collect();
        features
            .iter()
            .all(|f| ok(f))
            .then(|| features.iter().map(|f| f.to_string()).collect())
    };
    let mut on = parse(lines.next()?)?;
    for line in lines {
        let next = parse(line)?;
        on.retain(|f| next.contains(f));
    }
    Some(on)
}

/// The extra test runs [`all_on_runs`] finds: `(member, its extras)` for each member to run with them, and the
/// names of the members whose extras the workspace run already covers.
pub type AllOn = (Vec<(String, Vec<String>)>, Vec<String>);

/// Each workspace member in `root` with extras the workspace build does not turn on, with all its extras: the
/// `cargo test -p <name> --features <extras>` runs the tests and answer-key checks add. Also the members whose
/// extras the workspace run covers, for the report. An error when metadata cannot be read.
pub fn all_on_runs(root: &Path) -> Result<AllOn> {
    let meta = crate::gate::checks::static_checks::metadata(root)?;
    let packages = meta["packages"]
        .as_array()
        .context("no packages in metadata")?;
    let (mut runs, mut covered) = (Vec::new(), Vec::new());
    for package in packages {
        let extras = extra_features(package, NOT_ON_LINUX);
        let (Some(name), Some(id)) = (package["name"].as_str(), package["id"].as_str()) else {
            continue;
        };
        if extras.is_empty() {
            continue;
        }
        let on = tree_features(root, id).unwrap_or_default();
        let uncovered: Vec<&String> = extras.iter().filter(|f| !on.contains(*f)).collect();
        if uncovered.is_empty() {
            covered.push(name.to_string());
        } else {
            runs.push((name.to_string(), extras));
        }
    }
    Ok((runs, covered))
}

/// The features the workspace build gives the package `id` in every context, or `None` if cargo cannot say.
fn tree_features(root: &Path, id: &str) -> Option<BTreeSet<String>> {
    let mut cmd = std::process::Command::new("cargo");
    crate::gate::env::scrub(&mut cmd);
    let out = cmd
        .current_dir(root)
        .args([
            "tree",
            "--workspace",
            "--offline",
            "-e",
            "features",
            "-i",
            id,
        ])
        .args(["--depth", "0", "--prefix", "none", "-f", "{f}"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    covered_from_tree(&String::from_utf8_lossy(&out.stdout))
}
