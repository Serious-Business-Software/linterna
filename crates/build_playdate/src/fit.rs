//! Whether a game can run on the device at all, read from its text and from what it is built from. Nothing is built for
//! this, so a game that cannot says so at once.

use crate::settings::Settings;
use crate::tools::{TARGET, metadata};
use anyhow::{Context, Result, ensure};
use builders::{GameInfo, Need};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::process::Command;

const PAGE: &str = "docs/site/platforms/one-bit-handhelds.md";

/// The first thing that keeps `game` from running there.
pub(crate) fn check(game: &GameInfo, settings: &Settings) -> Result<Option<Need>> {
    let package = &game.package;
    let need = |what: String, fix: String| Ok(Some(Need::new(what, format!("{fix} See {PAGE}."))));
    if !mentions(&game.dir.join("src"), "const ONE_BIT")? {
        return need(
            format!("{package} is not a one-bit game, and the device shows only black and white"),
            "Draw it for that and set `Game::ONE_BIT`.".into(),
        );
    }
    // Without a lock there is nothing to go by yet, and asking cargo would write one. A release makes it first.
    if !game.root.join("Cargo.lock").is_file() {
        return Ok(None);
    }
    let used = used(game, settings)?;
    if !used.iter().any(|(name, _)| name.starts_with("handheld ")) {
        return need(
            format!("{package} does not run on `handheld`, which plays it on the device"),
            "Depend on it, and give the device a `runner` function.".into(),
        );
    }
    let roots = roots(&metadata(game)?);
    let needs_std = |(name, features): &(String, String)| -> bool {
        // `std` turned on, or a crate that never says it can do without.
        let root = roots.get(name).map(fs::read_to_string);
        features.split(',').any(|feature| feature == "std")
            || root.is_some_and(|text| text.is_ok_and(|text| !without_std(&text)))
    };
    let named: BTreeSet<&str> = used
        .iter()
        .filter(|one| needs_std(one))
        .filter_map(|(name, _)| name.split(' ').next())
        .collect();
    if named.is_empty() {
        return Ok(None);
    }
    let named = Vec::from_iter(named).join(", ");
    need(
        format!("{package} needs the standard library, which the device does not have, for: {named}"),
        "Start the game's lib.rs with `#![no_std]`, and keep what needs more behind a default feature, which this \
         release turns off."
            .into(),
    )
}

/// Whether a Rust file in `folder` has `text` outside a comment.
fn mentions(folder: &Path, text: &str) -> Result<bool> {
    let failed = || format!("reading {}", folder.display());
    for entry in fs::read_dir(folder).with_context(failed)? {
        let path = entry?.path();
        let found = if path.is_dir() {
            mentions(&path, text)?
        } else if path.extension().is_some_and(|end| end == "rs") {
            has(&fs::read_to_string(&path).with_context(failed)?, text)
        } else {
            false
        };
        if found {
            return Ok(true);
        }
    }
    Ok(false)
}

fn has(code: &str, text: &str) -> bool {
    code.lines()
        .any(|line| !line.trim_start().starts_with("//") && line.contains(text))
}

fn without_std(root: &str) -> bool {
    has(root, "no_std")
}

/// The crates in the game's build for the device, as `name v1.2.3`, each with its features.
fn used(game: &GameInfo, settings: &Settings) -> Result<Vec<(String, String)>> {
    let mut cargo = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    cargo
        .current_dir(&game.root)
        .args(["tree", "--locked", "-p", &game.package])
        .args(["--no-default-features", "--features"])
        .arg(settings.features.join(","))
        .args(["--target", TARGET, "-e", "normal,no-proc-macro"])
        .args(["--prefix", "none", "--format", "{p}|{f}"]);
    let output = cargo.output().context("could not start cargo")?;
    let errors = String::from_utf8_lossy(&output.stderr);
    ensure!(
        output.status.success(),
        "cargo cannot say what {} is built from: {}",
        game.package,
        errors.trim()
    );
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    let one = |line: &str| {
        let (package, features) = line.split_once('|')?;
        let mut words = package.split(' ');
        let name = format!("{} {}", words.next()?, words.next()?);
        // Behind them `(*)` says that it was listed before.
        let features = features.split(' ').next().unwrap_or("");
        Some((name, features.to_string()))
    };
    Ok(text.lines().filter_map(one).collect())
}

/// The file that each package's library starts with.
fn roots(metadata: &Value) -> BTreeMap<String, String> {
    let list = |value: &Value| value.as_array().cloned().unwrap_or_default();
    let mut roots = BTreeMap::new();
    for package in list(&metadata["packages"]) {
        let is_library = |target: &Value| {
            list(&target["kind"])
                .iter()
                .any(|kind| kind == "lib" || kind == "rlib")
        };
        let library = list(&package["targets"]).into_iter().find(is_library);
        let root = library.and_then(|target| target["src_path"].as_str().map(String::from));
        if let (Some(name), Some(version), Some(root)) =
            (package["name"].as_str(), package["version"].as_str(), root)
        {
            roots.insert(format!("{name} v{version}"), root);
        }
    }
    roots
}
