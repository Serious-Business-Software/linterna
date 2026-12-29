//! `linterna pack`: build and inspect `.lpak` content packs from the command line.

use crate::file_output::write_atomic;
use anyhow::{Context, bail};
use clap::{Args, Subcommand};
use game::content::{Limits, Pack};
use serde::Serialize;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Arguments for `linterna pack`.
#[derive(Args, Debug)]
pub struct PackArgs {
    #[command(subcommand)]
    pub command: PackCommand,
}

/// Subcommands under `linterna pack`.
#[derive(Subcommand, Debug)]
pub enum PackCommand {
    /// Build a `.lpak` file from a pack folder and print a JSON summary.
    Build {
        /// Pack folder containing `pack.json` and content files.
        dir: PathBuf,
        /// Output `.lpak` file path.
        #[arg(long)]
        out: PathBuf,
        /// Store every file uncompressed instead of deflating.
        #[arg(long)]
        no_compress: bool,
    },
    /// Inspect a pack folder or `.lpak` file and print a JSON summary.
    Inspect {
        /// Path to a pack folder or `.lpak` file.
        path: PathBuf,
    },
}

#[derive(Serialize)]
struct BuildSummary<'a> {
    id: &'a str,
    version: &'a str,
    hash: String,
    files: usize,
    bytes: u64,
    lpak_bytes: u64,
    compressed: bool,
    path: String,
}

#[derive(Serialize)]
struct InspectSummary<'a> {
    id: &'a str,
    version: &'a str,
    hash: String,
    files: usize,
    bytes: u64,
    paths: Vec<&'a str>,
}

/// Runs `linterna pack`.
pub fn run(args: PackArgs) -> anyhow::Result<()> {
    match args.command {
        PackCommand::Build {
            dir,
            out,
            no_compress,
        } => run_build(&dir, &out, no_compress),
        PackCommand::Inspect { path } => run_inspect(&path),
    }
}

fn run_build(dir: &Path, out: &Path, no_compress: bool) -> anyhow::Result<()> {
    let limits = Limits::default();
    let pack = load_folder(dir, &limits)?;
    let compressed = !no_compress;
    let lpak = pack.to_lpak(compressed);
    write_atomic(out, &lpak)?;
    let summary = BuildSummary {
        id: pack.id(),
        version: &pack.manifest().version,
        hash: pack.hash().to_hex(),
        files: pack.paths().count(),
        bytes: pack.bytes(),
        lpak_bytes: lpak.len() as u64,
        compressed,
        path: out.display().to_string(),
    };
    println!("{}", serde_json::to_string(&summary)?);
    Ok(())
}

fn run_inspect(path: &Path) -> anyhow::Result<()> {
    let limits = Limits::default();
    let meta = std::fs::metadata(path).with_context(|| format!("inspecting {}", path.display()))?;
    let pack = if meta.is_dir() {
        load_folder(path, &limits)?
    } else if meta.is_file() {
        load_lpak_file(path, &meta, &limits)?
    } else {
        bail!("{} is not a regular file or folder", path.display());
    };
    let paths: Vec<&str> = pack.paths().map(|p| p.as_str()).collect();
    let summary = InspectSummary {
        id: pack.id(),
        version: &pack.manifest().version,
        hash: pack.hash().to_hex(),
        files: paths.len(),
        bytes: pack.bytes(),
        paths,
    };
    println!("{}", serde_json::to_string(&summary)?);
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
fn load_folder(dir: &Path, limits: &Limits) -> anyhow::Result<Pack> {
    Pack::from_folder(dir, limits).with_context(|| format!("loading pack folder {}", dir.display()))
}

#[cfg(target_arch = "wasm32")]
fn load_folder(_dir: &Path, _limits: &Limits) -> anyhow::Result<Pack> {
    bail!("loading pack folders is not available on wasm32")
}

fn max_lpak_bytes(limits: &Limits) -> u64 {
    let header = 16u64 + u64::from(limits.manifest_bytes);
    let table =
        u64::from(limits.files).saturating_mul(51 + game::content::path::MAX_PATH_BYTES as u64);
    limits
        .pack_bytes
        .saturating_add(header)
        .saturating_add(table)
}

fn load_lpak_file(path: &Path, meta: &std::fs::Metadata, limits: &Limits) -> anyhow::Result<Pack> {
    let max_bytes = max_lpak_bytes(limits);
    if meta.len() > max_bytes {
        bail!(
            "{} is larger than the maximum .lpak size of {max_bytes} bytes",
            path.display()
        );
    }
    let file = std::fs::File::open(path).with_context(|| format!("opening {}", path.display()))?;
    let open_meta = file
        .metadata()
        .with_context(|| format!("inspecting {}", path.display()))?;
    if !open_meta.is_file() {
        bail!("{} is not a regular file", path.display());
    }
    if open_meta.len() > max_bytes {
        bail!(
            "{} is larger than the maximum .lpak size of {max_bytes} bytes",
            path.display()
        );
    }
    let cap = usize::try_from(open_meta.len().min(1024 * 1024)).unwrap_or(0);
    let mut bytes = Vec::with_capacity(cap);
    file.take(max_bytes.saturating_add(1))
        .read_to_end(&mut bytes)
        .with_context(|| format!("reading {}", path.display()))?;
    if bytes.len() as u64 > max_bytes {
        bail!(
            "{} is larger than the maximum .lpak size of {max_bytes} bytes",
            path.display()
        );
    }
    Pack::from_lpak(&bytes, limits).with_context(|| format!("loading {}", path.display()))
}
