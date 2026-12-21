//! `linterna pack`: build and inspect `.lpak` content packs from the command line.

use anyhow::{Context, bail};
use clap::{Args, Subcommand};
use game::content::{Limits, Pack};
use serde::Serialize;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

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

fn is_directory_style(path: &Path) -> bool {
    let bytes = path.as_os_str().as_encoded_bytes();
    bytes.ends_with(b"/")
        || bytes.ends_with(b"/.")
        || (cfg!(windows) && (bytes.ends_with(b"\\") || bytes.ends_with(b"\\.")))
}

fn write_atomic(out: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    if out.file_name().is_none() || is_directory_style(out) {
        bail!("output path {} is not a file", out.display());
    }
    if std::fs::symlink_metadata(out).is_ok_and(|m| m.is_dir())
        || std::fs::metadata(out).is_ok_and(|m| m.is_dir())
    {
        bail!("refusing to overwrite directory {}", out.display());
    }
    if let Some(parent) = out.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("creating parent directory {}", parent.display()))?;
    }

    let (temp_path, mut file) = create_temp_beside(out)?;
    let write_res = (|| -> std::io::Result<()> {
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(())
    })();
    drop(file);
    if let Err(err) = write_res {
        let _ = std::fs::remove_file(&temp_path);
        return Err(err).with_context(|| format!("writing {}", out.display()));
    }
    if let Err(err) = std::fs::rename(&temp_path, out) {
        let _ = std::fs::remove_file(&temp_path);
        return Err(err).with_context(|| format!("writing {}", out.display()));
    }
    Ok(())
}

fn create_temp_beside(out: &Path) -> anyhow::Result<(PathBuf, std::fs::File)> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let pid = std::process::id();
    for _ in 0..16 {
        let seq = NEXT.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let temp = out.with_file_name(format!(".linterna-pack.{pid}.{nanos}.{seq}.tmp"));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
        {
            Ok(file) => return Ok((temp, file)),
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(err) => {
                return Err(err)
                    .with_context(|| format!("creating temporary file for {}", out.display()));
            }
        }
    }
    bail!(
        "could not allocate a unique temporary file beside {}",
        out.display()
    )
}
