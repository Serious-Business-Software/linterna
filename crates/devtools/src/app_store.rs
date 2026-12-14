//! `cargo xtask screenshots <game> --app-store [--out dir]` (Q3-3): the game's App Store screenshots at every display
//! size App Store Connect needs (the table is `runtime::app_store::STORE_DISPLAYS`), written to
//! `dist/app-store/<Name>/` by default. It runs the game's own binary with `LINTERNA_APP_STORE_SCREENSHOTS` set, so
//! `linterna::Play::run` draws `Game::store_scenes` headlessly and returns without opening a window.

use crate::ios::display_name;
use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};
use std::process::Command;

/// The variable `linterna::Play::run` reads (`linterna::APP_STORE_SCREENSHOTS_ENV`).
pub const ENV: &str = "LINTERNA_APP_STORE_SCREENSHOTS";
/// The variable `linterna::Play::run` reads (`linterna::PLAY_STORE_SCREENSHOTS_ENV`).
pub const PLAY_STORE_ENV: &str = "LINTERNA_PLAY_STORE_SCREENSHOTS";

fn default_out_dir(root: &Path, subdir: &str, package: &str, out: Option<&Path>) -> PathBuf {
    match out {
        Some(out) if out.is_absolute() => out.to_path_buf(),
        Some(out) => root.join(out),
        None => root
            .join(subdir)
            .join(display_name(package).replace(' ', "")),
    }
}

/// Where the App Store screenshots of `package` go: `out` (relative to `root` unless absolute), or `dist/app-store/<Name>/`.
pub fn out_dir(root: &Path, package: &str, out: Option<&Path>) -> PathBuf {
    default_out_dir(root, "dist/app-store", package, out)
}

/// Where the Play Store screenshots of `package` go: `out` (relative to `root` unless absolute), or `dist/play-store/<Name>/`.
pub fn play_store_out_dir(root: &Path, package: &str, out: Option<&Path>) -> PathBuf {
    default_out_dir(root, "dist/play-store", package, out)
}

fn command_with_env(root: &Path, package: &str, dir: &Path, env_var: &str) -> Command {
    let mut cargo = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    cargo
        .current_dir(root)
        .args(["run", "--locked", "-p", package, "--bin", package])
        .env(env_var, dir)
        .env("LINTERNA_NO_DEVICES", "1");
    cargo
}

/// The command that builds and runs `package`'s binary to write its App Store screenshots into `dir`.
pub fn command(root: &Path, package: &str, dir: &Path) -> Command {
    command_with_env(root, package, dir, ENV)
}

/// The command that builds and runs `package`'s binary to write its Play Store screenshots into `dir`.
pub fn play_store_command(root: &Path, package: &str, dir: &Path) -> Command {
    command_with_env(root, package, dir, PLAY_STORE_ENV)
}

fn capture_with(
    root: &Path,
    package: &str,
    dir: PathBuf,
    env_var: &str,
    label: &str,
) -> Result<PathBuf> {
    let status = command_with_env(root, package, &dir, env_var)
        .status()
        .context("could not start cargo")?;
    if !status.success() {
        bail!("{package}'s {label} screenshots failed ({status})");
    }
    println!("{label} screenshots in {}", dir.display());
    Ok(dir)
}

/// Writes `package`'s App Store screenshots and returns their folder.
pub fn screenshots(root: &Path, package: &str, out: Option<&Path>) -> Result<PathBuf> {
    let dir = out_dir(root, package, out);
    capture_with(root, package, dir, ENV, "App Store")
}

/// Writes `package`'s Google Play Store screenshots and returns their folder.
pub fn play_store_screenshots(root: &Path, package: &str, out: Option<&Path>) -> Result<PathBuf> {
    let dir = play_store_out_dir(root, package, out);
    capture_with(root, package, dir, PLAY_STORE_ENV, "Play Store")
}
