//! The environment cargo runs in: no override files in ancestor directories, no override variables.

use super::git::git_bytes;
use anyhow::{Result, bail};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

const SCRUBBED: [&str; 8] = [
    "RUSTFLAGS",
    "RUSTDOCFLAGS",
    "RUSTC_WRAPPER",
    "RUSTC_WORKSPACE_WRAPPER",
    "RUSTC",
    "RUSTDOC",
    "RUSTUP_TOOLCHAIN",
    "RUSTC_BOOTSTRAP",
];
const OVERRIDES: [&str; 4] = [
    ".cargo/config",
    ".cargo/config.toml",
    "rust-toolchain",
    "rust-toolchain.toml",
];

/// Removes every `CARGO_*` and `__CARGO*` variable except `CARGO_HOME`, every `GIT_*` variable, `PROPTEST_*` and the
/// compiler selectors in `SCRUBBED`.
pub fn scrub_from(cmd: &mut Command, vars: impl Iterator<Item = OsString>) {
    for name in vars {
        let s = name.to_string_lossy();
        let cargo = (s.starts_with("CARGO_") && s != "CARGO_HOME") || s.starts_with("__CARGO");
        // `GIT_*` (GIT_DIR, GIT_WORK_TREE, GIT_INDEX_FILE, GIT_CONFIG*, ..) would point a test's temporary
        // repository, or any git a child runs, at the real one.
        let git = s.starts_with("GIT_");
        if cargo || git || s.starts_with("PROPTEST_") || SCRUBBED.contains(&&*s) {
            cmd.env_remove(&name);
        }
    }
}

/// `scrub_from` the current process environment. Set `CARGO_TARGET_DIR` after calling it, not before.
pub fn scrub(cmd: &mut Command) {
    scrub_from(cmd, std::env::vars_os().map(|(k, _)| k));
}

/// Fails if cargo, run in `<main_root>/.worktrees/*`, would read a config or toolchain override from an ancestor
/// directory. Exempt: `<cargo_home>/config.toml` (its SHA-256 is returned for the report) and the main checkout's own
/// files when they equal the blob in `parent` (the gate's parent commit).
pub fn check_environment(main_root: &Path, cargo_home: &Path, parent: &str) -> Result<String> {
    let start = main_root.join(".worktrees");
    let start = start.canonicalize().unwrap_or(start);
    let main = main_root.canonicalize().unwrap_or(main_root.to_path_buf());
    let home_config = cargo_home.join("config.toml");
    let home_config = home_config.canonicalize().unwrap_or(home_config);
    let mut bad: Vec<PathBuf> = Vec::new();
    for dir in start.ancestors() {
        for rel in OVERRIDES {
            let file = dir.join(rel);
            let blob = git_bytes(&main, &["show", &format!("{parent}:{rel}")]).ok();
            let own = dir == main && blob.is_some() && blob == std::fs::read(&file).ok();
            if file.symlink_metadata().is_ok() && file != home_config && !own {
                bad.push(file);
            }
        }
    }
    if !bad.is_empty() {
        bail!("cargo would read override files outside the checkouts: {bad:?}; remove them");
    }
    let out = Command::new("shasum")
        .args(["-a", "256"])
        .arg(&home_config)
        .output();
    let text = out.ok().filter(|o| o.status.success());
    let text = text.map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
    let sum = text.as_deref().and_then(|t| t.split_whitespace().next());
    Ok(format!(
        "no override files above the worktrees; CARGO_HOME config sha256 {}",
        sum.unwrap_or("unreadable")
    ))
}
