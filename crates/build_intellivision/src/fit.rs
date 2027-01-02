//! Pre-build `#![no_std]` fit check for Mattel Intellivision cartridge games.

use crate::settings::Settings;
use anyhow::{Context, Result, ensure};
use builders::{GameInfo, Need};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

pub const TARGET: &str = "wasm32-unknown-unknown";
const DOC_PAGE: &str = "docs/site/platforms/intellivision.md";

/// Returns the first requirement blocking `game` from compiling for Intellivision without building anything.
pub(crate) fn check(game: &GameInfo, settings: &Settings) -> Result<Option<Need>> {
    let package = &game.package;
    let make_need =
        |what: String, fix: &str| Ok(Some(Need::new(what, format!("{fix} See {DOC_PAGE}."))));

    if !folder_mentions_no_std(&game.dir.join("src"))? {
        return make_need(
            format!(
                "{package} needs the standard library, which the Intellivision does not have, for: {package}"
            ),
            "Start the game's lib.rs with `#![no_std]`, and keep desktop window dependencies behind a default feature.",
        );
    }

    if !game.root.join("Cargo.lock").is_file() {
        return Ok(None);
    }

    let tree = used_crates(game, settings)?;
    let meta = workspace_metadata(game)?;
    let crate_roots = library_roots(&meta);

    let requires_std = |(pkg_id, feats): &(String, String)| -> bool {
        let root_text = crate_roots
            .get(pkg_id)
            .and_then(|p| fs::read_to_string(p).ok());
        feats.split(',').any(|f| f == "std")
            || root_text.is_some_and(|src| !has_uncommented(&src, "no_std"))
    };

    let std_crates: BTreeSet<&str> = tree
        .iter()
        .filter(|entry| requires_std(entry))
        .filter_map(|(pkg_id, _)| pkg_id.split(' ').next())
        .collect();

    if std_crates.is_empty() {
        return Ok(None);
    }
    let list = Vec::from_iter(std_crates).join(", ");
    make_need(
        format!(
            "{package} needs the standard library, which the Intellivision does not have, for: {list}"
        ),
        "Start the game's lib.rs with `#![no_std]`, and keep what needs more behind a default feature, which this \
         release turns off.",
    )
}

fn folder_mentions_no_std(dir: &Path) -> Result<bool> {
    let err_ctx = || format!("reading {}", dir.display());
    for entry in fs::read_dir(dir).with_context(err_ctx)? {
        let path = entry?.path();
        if path.is_dir() {
            if folder_mentions_no_std(&path)? {
                return Ok(true);
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            let text = fs::read_to_string(&path).with_context(err_ctx)?;
            if has_uncommented(&text, "no_std") {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn has_uncommented(code: &str, needle: &str) -> bool {
    code.lines()
        .any(|line| !line.trim_start().starts_with("//") && line.contains(needle))
}

fn used_crates(game: &GameInfo, settings: &Settings) -> Result<Vec<(String, String)>> {
    let cargo_bin = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let mut cmd = Command::new(cargo_bin);
    cmd.current_dir(&game.root)
        .args(["tree", "--locked", "-p", &game.package])
        .args(["--no-default-features", "--features"])
        .arg(settings.features.join(","))
        .args(["--target", TARGET, "-e", "normal,no-proc-macro"])
        .args(["--prefix", "none", "--format", "{p}|{f}"]);
    let out = cmd.output().context("could not start cargo tree")?;
    let stderr = String::from_utf8_lossy(&out.stderr);
    ensure!(
        out.status.success(),
        "cargo cannot say what {} is built from: {}",
        game.package,
        stderr.trim()
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    let parse_line = |line: &str| {
        let (pkg, feats) = line.split_once('|')?;
        let mut words = pkg.split(' ');
        let id = format!("{} {}", words.next()?, words.next()?);
        let feat_csv = feats.split(' ').next().unwrap_or("");
        Some((id, feat_csv.to_string()))
    };
    Ok(stdout.lines().filter_map(parse_line).collect())
}

pub(crate) fn workspace_metadata(game: &GameInfo) -> Result<Value> {
    let cargo_bin = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let out = Command::new(cargo_bin)
        .current_dir(&game.root)
        .args(["metadata", "--locked", "--format-version", "1"])
        .stderr(Stdio::inherit())
        .output()
        .context("could not start cargo metadata")?;
    ensure!(
        out.status.success(),
        "cargo metadata failed ({})",
        out.status
    );
    Ok(serde_json::from_slice(&out.stdout)?)
}

fn library_roots(meta: &Value) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let Some(pkgs) = meta["packages"].as_array() else {
        return map;
    };
    for pkg in pkgs {
        let Some(targets) = pkg["targets"].as_array() else {
            continue;
        };
        let lib = targets.iter().find(|t| {
            t["kind"]
                .as_array()
                .is_some_and(|ks| ks.iter().any(|k| k == "lib" || k == "rlib"))
        });
        if let (Some(name), Some(ver), Some(src)) = (
            pkg["name"].as_str(),
            pkg["version"].as_str(),
            lib.and_then(|t| t["src_path"].as_str()),
        ) {
            map.insert(format!("{name} v{ver}"), src.to_string());
        }
    }
    map
}
