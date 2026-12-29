//! Atomic command-line file output.

use anyhow::{Context, bail};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

fn is_directory_style(path: &Path) -> bool {
    let bytes = path.as_os_str().as_encoded_bytes();
    bytes.ends_with(b"/")
        || bytes.ends_with(b"/.")
        || (cfg!(windows) && (bytes.ends_with(b"\\") || bytes.ends_with(b"\\.")))
}

pub(crate) fn write_atomic(out: &Path, bytes: &[u8]) -> anyhow::Result<()> {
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
        let temp = out.with_file_name(format!(".linterna-output.{pid}.{nanos}.{seq}.tmp"));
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
