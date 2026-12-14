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
