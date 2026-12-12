//! `cargo xtask clip <game> <replay> --from A --to B [--every N] [--size WxH] [--out file] [--png]` (QW-2c): a
//! replay's tick range drawn headlessly to an animated GIF, or a folder of PNGs. It runs the game's own binary with
//! `LINTERNA_CLIP` set to the request as JSON, so `linterna::Play::run` writes the clip and returns without opening
//! a window.

use anyhow::{Context, Result, bail};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The variable `linterna::Play::run` reads (`linterna::CLIP_ENV`).
pub const ENV: &str = "LINTERNA_CLIP";

/// What the game's binary is asked to write; the JSON form of `linterna::ClipRequest`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Request {
    pub replay: PathBuf,
    pub spec: Spec,
    pub out: PathBuf,
    pub png: bool,
}

/// The JSON form of `runtime::clip::ClipSpec`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Spec {
    pub from: u32,
    pub to: u32,
    pub every: u32,
    pub size: [u32; 2],
}

/// Reads `640x360` as a size.
pub fn parse_size(text: &str) -> Result<[u32; 2]> {
    let (w, h) = text
        .split_once('x')
        .with_context(|| format!("a size is WIDTHxHEIGHT, such as 640x360, not {text:?}"))?;
    Ok([w.trim().parse()?, h.trim().parse()?])
}

/// `path` against `root` unless absolute.
fn rooted(root: &Path, path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        root.join(path)
    }
}

/// The request for `replay` (relative to `root` unless absolute), written to `out`, or by default
/// `dist/clips/<replay file stem>.gif` (a folder of the same name with `png`).
pub fn request(root: &Path, replay: &Path, spec: Spec, out: Option<&Path>, png: bool) -> Request {
    let stem = replay
        .file_stem()
        .map_or("clip".into(), |s| s.to_string_lossy());
    let default = root.join("dist/clips").join(if png {
        stem.to_string()
    } else {
        format!("{stem}.gif")
    });
    Request {
        replay: rooted(root, replay),
        spec,
        out: out.map_or(default, |o| rooted(root, o)),
        png,
    }
}

/// The command that builds and runs `package`'s binary to write `request`.
pub fn command(root: &Path, package: &str, request: &Request) -> Result<Command> {
    let mut cargo = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    cargo
        .current_dir(root)
        .args(["run", "--locked", "-p", package, "--bin", package])
        .env(ENV, serde_json::to_string(request)?)
        .env("LINTERNA_NO_DEVICES", "1");
    Ok(cargo)
}

/// Writes the clip and returns where it went.
pub fn clip(root: &Path, package: &str, request: &Request) -> Result<PathBuf> {
    if let Some(dir) = request.out.parent().filter(|_| !request.png) {
        std::fs::create_dir_all(dir)?;
    }
    let status = command(root, package, request)?
        .status()
        .context("could not start cargo")?;
    if !status.success() {
        bail!("{package}'s clip failed ({status})");
    }
    println!("clip in {}", request.out.display());
    Ok(request.out.clone())
}
