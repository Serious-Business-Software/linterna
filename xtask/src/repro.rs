//! `cargo xtask repro <bundle> --package <pkg> [--bin <bin>] [--expect "<query>"]` (BR-6): turns a bug report into a
//! failing regression test. It links no game: it finds the package's folder and binary with `cargo metadata` and
//! runs that binary with `LINTERNA_REPRO` set to the request, so `linterna::Play::run` checks the report reproduces
//! bit for bit and writes the test into the package's `tests/` folder without opening a window.

use anyhow::{Context, Result, bail};
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The variable `linterna::Play::run` reads (`linterna::repro::REPRO_ENV`).
pub const ENV: &str = "LINTERNA_REPRO";

/// What the game's binary is asked to do; the JSON form of `linterna::repro::ReproRequest`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Request {
    pub bundle: PathBuf,
    pub tests: PathBuf,
    pub expect: Option<String>,
}

/// The package's folder and the binary that plays the game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub dir: PathBuf,
    pub bin: String,
}

/// The `game` named by the bundle (or plain replay) at `path`, or by the report in `path` when it is a report
/// folder: its `bundle.json`, or `replay.json` for a report written before bundles.
pub fn bundle_game(path: &Path) -> Result<String> {
    let file = match path.is_dir() {
        true if path.join("bundle.json").exists() => path.join("bundle.json"),
        true => path.join("replay.json"),
        false => path.to_path_buf(),
    };
    let text =
        std::fs::read_to_string(&file).with_context(|| format!("reading {}", file.display()))?;
    let value: Value =
        serde_json::from_str(&text).with_context(|| format!("reading {}", file.display()))?;
    match value["game"].as_str() {
        Some(game) => Ok(game.to_string()),
        None => bail!(
            "{} names no game; is it a bug report bundle?",
            file.display()
        ),
    }
}

/// Picks `package`'s folder and binary from `cargo metadata` output: `bin` when given, else the binary named like
/// the game, else the one named like the package.
pub fn target(metadata: &Value, package: &str, bin: Option<&str>, game: &str) -> Result<Target> {
    let packages = metadata["packages"]
        .as_array()
        .map_or(&[][..], Vec::as_slice);
    let Some(pkg) = packages.iter().find(|p| p["name"] == package) else {
        let names: Vec<&str> = packages.iter().filter_map(|p| p["name"].as_str()).collect();
        bail!(
            "no package {package:?}; the workspace has {}",
            names.join(", ")
        );
    };
    let bins: Vec<&str> = pkg["targets"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|t| {
            t["kind"]
                .as_array()
                .is_some_and(|k| k.iter().any(|k| k == "bin"))
        })
        .filter_map(|t| t["name"].as_str())
        .collect();
    if bins.is_empty() {
        bail!("package {package:?} has no binary to run the game with");
    }
    let chosen = match bin {
        Some(b) if bins.contains(&b) => b,
        Some(b) => bail!(
            "package {package:?} has no binary {b:?}; it has {}",
            bins.join(", ")
        ),
        None => match [game, package].into_iter().find(|n| bins.contains(n)) {
            Some(b) => b,
            None => bail!(
                "package {package:?} has no binary named {game:?} or {package:?}; pick one with --bin: {}",
                bins.join(", ")
            ),
        },
    };
    let manifest = pkg["manifest_path"]
        .as_str()
        .context("cargo metadata gave no manifest path")?;
    let dir = Path::new(manifest)
        .parent()
        .context("a manifest path with no folder")?;
    Ok(Target {
        dir: dir.to_path_buf(),
        bin: chosen.to_string(),
    })
}

/// The request for `bundle` (relative to `root` unless absolute), writing into `package_dir/tests`.
pub fn request(root: &Path, bundle: &Path, package_dir: &Path, expect: Option<&str>) -> Request {
    Request {
        bundle: root.join(bundle),
        tests: package_dir.join("tests"),
        expect: expect.map(str::to_string),
    }
}

/// The command that builds and runs `package`'s binary `bin` to carry out `request`.
pub fn command(root: &Path, package: &str, bin: &str, request: &Request) -> Result<Command> {
    let mut cargo = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    cargo
        .current_dir(root)
        .args(["run", "--locked", "-p", package, "--bin", bin])
        .env(ENV, serde_json::to_string(request)?)
        .env("LINTERNA_NO_DEVICES", "1");
    Ok(cargo)
}

/// Runs `cargo xtask repro`.
pub fn repro(
    root: &Path,
    bundle: &Path,
    package: &str,
    bin: Option<&str>,
    expect: Option<&str>,
) -> Result<()> {
    let bundle = root.join(bundle);
    let game = bundle_game(&bundle)?;
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let out = Command::new(cargo)
        .current_dir(root)
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .output()
        .context("could not start cargo metadata")?;
    if !out.status.success() {
        bail!(
            "cargo metadata failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let metadata: Value = serde_json::from_slice(&out.stdout)?;
    let target = target(&metadata, package, bin, &game)?;
    let request = request(root, &bundle, &target.dir, expect);
    let before = test_files(&request.tests);
    let status = command(root, package, &target.bin, &request)?
        .status()
        .context("could not start cargo")?;
    if !status.success() {
        bail!(
            "{package}'s {} could not turn the report into a test ({status})",
            target.bin
        );
    }
    wrote_one(&before, &request.tests, &target.bin).map(drop)
}

/// The generated test files (`bug_*.rs`) in `tests`.
pub fn test_files(tests: &Path) -> BTreeSet<String> {
    let entries = std::fs::read_dir(tests).into_iter().flatten().flatten();
    entries
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("bug_") && n.ends_with(".rs"))
        .collect()
}

/// The test file a run of `bin` added to `tests`, or an error when it added none: a binary that exits without
/// playing through `linterna::Play::run`, or one built without its window feature, writes nothing.
pub fn wrote_one(before: &BTreeSet<String>, tests: &Path, bin: &str) -> Result<String> {
    match test_files(tests).difference(before).next() {
        Some(name) => Ok(name.clone()),
        None => bail!(
            "{bin} ran but wrote no test into {}: does it play through linterna::Play::run, with its window \
             feature on?",
            tests.display()
        ),
    }
}
