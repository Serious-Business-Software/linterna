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

/// Where the screenshots of `package` go: `out` (relative to `root` unless absolute), or `dist/app-store/<Name>/`.
pub fn out_dir(root: &Path, package: &str, out: Option<&Path>) -> PathBuf {
    match out {
        Some(out) if out.is_absolute() => out.to_path_buf(),
        Some(out) => root.join(out),
        None => root
            .join("dist/app-store")
            .join(display_name(package).replace(' ', "")),
    }
}

/// The command that builds and runs `package`'s binary to write its screenshots into `dir`.
pub fn command(root: &Path, package: &str, dir: &Path) -> Command {
    let mut cargo = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    cargo
        .current_dir(root)
        .args(["run", "--locked", "-p", package, "--bin", package])
        .env(ENV, dir)
        .env("LINTERNA_NO_DEVICES", "1");
    cargo
}

/// Writes `package`'s App Store screenshots and returns their folder.
pub fn screenshots(root: &Path, package: &str, out: Option<&Path>) -> Result<PathBuf> {
    let dir = out_dir(root, package, out);
    let status = command(root, package, &dir)
        .status()
        .context("could not start cargo")?;
    if !status.success() {
        bail!("{package}'s screenshots failed ({status})");
    }
    println!("App Store screenshots in {}", dir.display());
    Ok(dir)
}
