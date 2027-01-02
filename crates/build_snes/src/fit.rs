//! Static `#![no_std]` compatibility checks for Super NES cartridge builds.

use crate::settings::Settings;
use anyhow::{Context, Result, ensure};
use builders::{GameInfo, Need};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const WASM_TARGET: &str = "wasm32-unknown-unknown";
const DOCS_PAGE: &str = "docs/site/platforms/snes.md";

/// Inspects `game` and its locked dependency graph (with default features off + `snes_features`) to verify
/// `#![no_std]` compatibility before staging or compiling anything.
pub fn check(game: &GameInfo, settings: &Settings) -> Result<Option<Need>> {
    // Before a repository has a Cargo.lock (such as `builders::conformance::sample_game`), do not run cargo commands
    // that would mutate or require a lockfile.
    if !game.root.join("Cargo.lock").is_file() {
        return Ok(None);
    }

    let meta = cargo_metadata(game)?;
    if snes_dependency_keys(&meta, game).is_err() {
        return Ok(Some(Need::new(
            format!(
                "{} cannot find the `snes` runtime crate in its workspace or engine dependencies",
                game.package
            ),
            format!("Depend on `snes` (with `default-features = false`). See {DOCS_PAGE}."),
        )));
    }

    let used = used_crates(game, settings)?;
    let lib_roots = package_lib_roots(&meta);

    let requires_std = |(pkg_id, feats): &(String, String)| -> bool {
        feats.split(',').any(|f| f == "std")
            || lib_roots
                .get(pkg_id)
                .and_then(|path| fs::read_to_string(path).ok())
                .is_some_and(|src| !declares_no_std(&src))
    };

    let offenders: BTreeSet<&str> = used
        .iter()
        .filter(|entry| requires_std(entry))
        .filter_map(|(pkg_id, _)| pkg_id.split(' ').next())
        .collect();

    if offenders.is_empty() {
        return Ok(None);
    }

    let list = Vec::from_iter(offenders).join(", ");
    Ok(Some(Need::new(
        format!(
            "{} needs the standard library, which the Super NES does not have, for: {list}",
            game.package
        ),
        format!(
            "Start the game's lib.rs with `#![no_std]`, and keep desktop window dependencies behind a default feature. \
             See {DOCS_PAGE}."
        ),
    )))
}

fn declares_no_std(src: &str) -> bool {
    src.lines()
        .any(|line| !line.trim_start().starts_with("//") && line.contains("no_std"))
}

fn used_crates(game: &GameInfo, settings: &Settings) -> Result<Vec<(String, String)>> {
    let mut cmd = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    cmd.current_dir(&game.root)
        .args(["tree", "--locked", "-p", &game.package])
        .arg("--no-default-features");
    if !settings.features.is_empty() {
        cmd.arg("--features").arg(settings.features.join(","));
    }
    cmd.args(["--target", WASM_TARGET, "-e", "normal,no-proc-macro"])
        .args(["--prefix", "none", "--format", "{p}|{f}"]);

    let output = cmd.output().context("could not start cargo tree")?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    ensure!(
        output.status.success(),
        "cargo cannot resolve {} for Super NES: {}",
        game.package,
        stderr.trim()
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut out = Vec::new();
    for line in stdout.lines() {
        let Some((pkg, feats)) = line.split_once('|') else {
            continue;
        };
        let mut words = pkg.split(' ');
        let (Some(name), Some(ver)) = (words.next(), words.next()) else {
            continue;
        };
        let clean_feats = feats.split(' ').next().unwrap_or("");
        out.push((format!("{name} {ver}"), clean_feats.to_string()));
    }
    Ok(out)
}

fn package_lib_roots(meta: &Value) -> BTreeMap<String, PathBuf> {
    let mut map = BTreeMap::new();
    let Some(packages) = meta["packages"].as_array() else {
        return map;
    };
    for pkg in packages {
        let (Some(name), Some(ver)) = (pkg["name"].as_str(), pkg["version"].as_str()) else {
            continue;
        };
        let lib_target = pkg["targets"].as_array().and_then(|targets| {
            targets.iter().find(|t| {
                t["kind"]
                    .as_array()
                    .is_some_and(|kinds| kinds.iter().any(|k| k == "lib" || k == "rlib"))
            })
        });
        if let Some(src_path) = lib_target.and_then(|t| t["src_path"].as_str()) {
            map.insert(format!("{name} v{ver}"), PathBuf::from(src_path));
        }
    }
    map
}

pub fn cargo_metadata(game: &GameInfo) -> Result<Value> {
    let output = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .current_dir(&game.root)
        .args(["metadata", "--locked", "--format-version", "1"])
        // Only what a cartridge can use, and not the packages of every other platform.
        .args(["--filter-platform", WASM_TARGET])
        .stderr(Stdio::inherit())
        .output()
        .context("could not start cargo metadata")?;
    ensure!(
        output.status.success(),
        "cargo metadata failed ({})",
        output.status
    );
    Ok(serde_json::from_slice(&output.stdout)?)
}

/// Resolves the Cargo dependency specification (`path = "..."` or `git = "...", rev = "..."`) for the `snes` crate.
pub fn snes_dependency_keys(meta: &Value, game: &GameInfo) -> Result<String> {
    let packages = meta["packages"]
        .as_array()
        .context("no packages in cargo metadata")?;
    if let Some(snes_pkg) = packages.iter().find(|p| p["name"] == "snes") {
        let folder = snes_pkg["manifest_path"]
            .as_str()
            .map(Path::new)
            .and_then(Path::parent)
            .context("snes package has no parent folder")?;
        return devtools::engine_source::keys(snes_pkg["source"].as_str(), &slashes(folder));
    }
    if let Some(linterna_pkg) = packages.iter().find(|p| p["name"] == "linterna") {
        let folder = linterna_pkg["manifest_path"]
            .as_str()
            .map(Path::new)
            .and_then(Path::parent)
            .context("linterna package has no parent folder")?;
        let sibling = folder.parent().map(|crates| crates.join("snes"));
        if let Some(snes_dir) = sibling.filter(|d| d.join("Cargo.toml").is_file()) {
            return devtools::engine_source::keys(
                linterna_pkg["source"].as_str(),
                &slashes(&snes_dir),
            );
        }
    }
    let fallback = game.root.join("crates/snes");
    ensure!(
        fallback.join("Cargo.toml").is_file(),
        "{} has no `snes` runtime dependency",
        game.package
    );
    Ok(format!("path = {:?}", slashes(&fallback)))
}

pub fn slashes(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}
