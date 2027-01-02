//! Verifies that a game crate and its dependency graph compile under `#![no_std]` for Atari 2600.

use crate::settings::Settings;
use crate::tools::{TARGET, metadata};
use anyhow::{Context, Result, ensure};
use builders::{GameInfo, Need};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::process::Command;

const PAGE: &str = "docs/site/platforms/atari-2600.md";

/// Returns the first compatibility obstacle preventing `game` from building as an Atari 2600 ROM.
pub(crate) fn check(game: &GameInfo, settings: &Settings) -> Result<Option<Need>> {
    let package = &game.package;
    let need = |what: String, fix: String| Ok(Some(Need::new(what, format!("{fix} See {PAGE}."))));

    if !mentions(&game.dir.join("src"), "no_std")? {
        return need(
            format!("{package} is not a `#![no_std]` game crate, which Atari 2600 cartridges require"),
            "Start the game's lib.rs with `#![no_std]` and gate any desktop window dependency behind a default feature."
                .into(),
        );
    }

    if !game.root.join("Cargo.lock").is_file() {
        return Ok(None);
    }

    let used = used(game, settings)?;
    let roots = roots(&metadata(game)?);
    let needs_std = |(name, features): &(String, String)| -> bool {
        let root = roots.get(name).map(fs::read_to_string);
        features.split(',').any(|f| f == "std")
            || root.is_some_and(|text| text.is_ok_and(|text| !has(&text, "no_std")))
    };
    let named: BTreeSet<&str> = used
        .iter()
        .filter(|entry| needs_std(entry))
        .filter_map(|(name, _)| name.split(' ').next())
        .collect();
    if named.is_empty() {
        return Ok(None);
    }
    let named = Vec::from_iter(named).join(", ");
    need(
        format!("{package} pulls in the standard library on Atari 2600 through: {named}"),
        "Keep `std` and `linterna` behind a default `desktop` feature so `--no-default-features` stays `#![no_std]`."
            .into(),
    )
}

fn mentions(folder: &Path, needle: &str) -> Result<bool> {
    if !folder.is_dir() {
        return Ok(false);
    }
    let failed = || format!("reading {}", folder.display());
    for entry in fs::read_dir(folder).with_context(failed)? {
        let path = entry?.path();
        let found = if path.is_dir() {
            mentions(&path, needle)?
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            has(&fs::read_to_string(&path).with_context(failed)?, needle)
        } else {
            false
        };
        if found {
            return Ok(true);
        }
    }
    Ok(false)
}

fn has(code: &str, needle: &str) -> bool {
    code.lines()
        .any(|line| !line.trim_start().starts_with("//") && line.contains(needle))
}

fn used(game: &GameInfo, settings: &Settings) -> Result<Vec<(String, String)>> {
    let mut cargo = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    cargo
        .current_dir(&game.root)
        .args(["tree", "--locked", "-p", &game.package])
        .arg("--no-default-features");
    if !settings.features.is_empty() {
        cargo.arg("--features").arg(settings.features.join(","));
    }
    cargo
        .args(["--target", TARGET, "-e", "normal,no-proc-macro"])
        .args(["--prefix", "none", "--format", "{p}|{f}"]);
    let output = cargo.output().context("could not start cargo")?;
    let errors = String::from_utf8_lossy(&output.stderr);
    ensure!(
        output.status.success(),
        "cargo cannot inspect dependencies of {}: {}",
        game.package,
        errors.trim()
    );
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    let parse_line = |line: &str| {
        let (pkg, feats) = line.split_once('|')?;
        let mut words = pkg.split(' ');
        let name = format!("{} {}", words.next()?, words.next()?);
        let feats = feats.split(' ').next().unwrap_or("");
        Some((name, feats.to_string()))
    };
    Ok(text.lines().filter_map(parse_line).collect())
}

fn roots(metadata: &Value) -> BTreeMap<String, String> {
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let mut map = BTreeMap::new();
    for pkg in list(&metadata["packages"]) {
        let is_lib = |t: &Value| list(&t["kind"]).iter().any(|k| k == "lib" || k == "rlib");
        let lib = list(&pkg["targets"]).into_iter().find(is_lib);
        let src = lib.and_then(|t| t["src_path"].as_str().map(String::from));
        if let (Some(name), Some(ver), Some(src)) =
            (pkg["name"].as_str(), pkg["version"].as_str(), src)
        {
            map.insert(format!("{name} v{ver}"), src);
        }
    }
    map
}
