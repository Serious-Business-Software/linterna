//! `cargo xtask downstream`: runs every game repository's tests against this checkout. Each game in
//! `xtask/downstream.txt` is cloned (or brought up to date) into `target/downstream/<name>/`, a `[patch]` config
//! points every engine package it names at this checkout, and `cargo test --workspace` runs there, every game sharing `target/downstream/target/`. It is not part
//! of the gate; run it before each engine release and before moving a game's pin.

use anyhow::{Context, Result, bail, ensure};
use std::path::{Path, PathBuf};
use std::process::Command;

/// The git URL the game repositories take the engine from.
pub const ENGINE_GIT: &str = "ssh://git@github.com/Serious-Business-Software/linterna.git";

/// One game repository: its folder name, git URL and branch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Repo {
    pub name: String,
    pub url: String,
    pub branch: String,
}

/// Reads the repository list: one `name url [branch]` per line; blank lines and `#` comments are skipped.
pub fn parse_repos(text: &str) -> Result<Vec<Repo>> {
    let mut repos = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split_whitespace().collect();
        let [name, url, rest @ ..] = fields.as_slice() else {
            bail!(
                "downstream list line {}: expected `name url [branch]`, got {line:?}",
                index + 1
            );
        };
        ensure!(
            rest.len() <= 1,
            "downstream list line {}: too many fields in {line:?}",
            index + 1
        );
        ensure!(
            !name.is_empty()
                && name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'),
            "downstream list line {}: {name:?} is not a plain folder name",
            index + 1
        );
        ensure!(
            url.contains(':') && !url.starts_with('.') && !url.starts_with('/'),
            "downstream list line {}: {url:?} is not a git URL",
            index + 1
        );
        let branch = rest.first().unwrap_or(&"develop");
        check_git_arg(url, "url").with_context(|| format!("downstream list line {}", index + 1))?;
        check_git_arg(branch, "branch")
            .with_context(|| format!("downstream list line {}", index + 1))?;
        repos.push(Repo {
            name: (*name).to_string(),
            url: (*url).to_string(),
            branch: rest.first().unwrap_or(&"develop").to_string(),
        });
    }
    Ok(repos)
}

/// Rejects a URL or branch that git would read as an option (a leading `-`) or that holds control characters.
pub fn check_git_arg(value: &str, what: &str) -> Result<()> {
    ensure!(
        !value.is_empty() && !value.starts_with('-') && !value.chars().any(char::is_control),
        "the {what} {value:?} must not start with `-` or hold control characters"
    );
    Ok(())
}

/// Where `repo` is cloned: `<root>/target/downstream/<name>`.
pub fn clone_dir(root: &Path, repo: &Repo) -> PathBuf {
    root.join("target").join("downstream").join(&repo.name)
}

/// The packages a game's manifest takes from [`ENGINE_GIT`], in order: every `name = { git = "<ENGINE_GIT>", ... }`.
pub fn engine_packages(manifest: &str) -> Vec<String> {
    manifest
        .lines()
        .filter_map(|line| {
            let (name, value) = line.split_once('=')?;
            let value: String = value.chars().filter(|c| !c.is_whitespace()).collect();
            value
                .starts_with(&format!("{{git=\"{ENGINE_GIT}\""))
                .then(|| name.trim().to_string())
        })
        .collect()
}

/// A cargo config that patches each of `packages` to `engine/crates/<package>`.
pub fn patch_toml(engine: &Path, packages: &[String]) -> String {
    let mut out = format!("[patch.\"{ENGINE_GIT}\"]\n");
    for package in packages {
        let path = engine.join("crates").join(package);
        out.push_str(&format!(
            "{package} = {{ path = \"{}\" }}\n",
            path.display()
        ));
    }
    out
}

fn run(command: &mut Command) -> Result<()> {
    let status = command
        .status()
        .with_context(|| format!("running {command:?}"))?;
    ensure!(status.success(), "{command:?} failed with {status}");
    Ok(())
}

/// Clones or updates every listed game and runs its tests against `root`; reports each result and fails if any did.
pub fn downstream(root: &Path, only: Option<&str>) -> Result<()> {
    let list = std::fs::read_to_string(root.join("xtask/downstream.txt"))
        .context("reading xtask/downstream.txt")?;
    let repos: Vec<Repo> = parse_repos(&list)?
        .into_iter()
        .filter(|r| only.is_none_or(|name| r.name == name))
        .collect();
    ensure!(
        !repos.is_empty(),
        "no game named {:?} in xtask/downstream.txt",
        only.unwrap_or("")
    );
    let mut failed = Vec::new();
    for repo in &repos {
        let dir = clone_dir(root, repo);
        if dir.join(".git").exists() {
            run(Command::new("git").arg("-C").arg(&dir).args([
                "fetch",
                "-q",
                "origin",
                "--",
                &repo.branch,
            ]))?;
            run(Command::new("git").arg("-C").arg(&dir).args([
                "reset",
                "-q",
                "--hard",
                "FETCH_HEAD",
            ]))?;
        } else {
            run(Command::new("git")
                .args(["clone", "-q", "--branch", &repo.branch, "--", &repo.url])
                .arg(&dir))?;
        }
        let manifest = std::fs::read_to_string(dir.join("Cargo.toml"))?;
        let config = dir.join("target").join("downstream-patch.toml");
        std::fs::create_dir_all(config.parent().unwrap_or(&dir))?;
        std::fs::write(&config, patch_toml(root, &engine_packages(&manifest)))?;
        let tested = run(Command::new("cargo")
            .current_dir(&dir)
            .arg("--config")
            .arg(&config)
            .args(["test", "--workspace"])
            .env("CARGO_TARGET_DIR", root.join("target/downstream/target")));
        println!(
            "downstream {}: {}",
            repo.name,
            if tested.is_ok() { "ok" } else { "FAILED" }
        );
        if tested.is_err() {
            failed.push(repo.name.clone());
        }
    }
    ensure!(
        failed.is_empty(),
        "downstream tests failed in {}",
        failed.join(", ")
    );
    Ok(())
}
