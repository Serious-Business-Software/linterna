//! The remote gate's third-party dependency cache (F-61).
//!
//! The cache is built once, by root, from the trusted judge's `Cargo.lock` before any candidate code runs. It holds
//! the judge workspace's `target/` after `cargo clean --workspace`: every third-party artifact remains, and every
//! workspace package is removed, so a seeded checkout must still compile its own workspace code. The judge's lock is
//! the only lock the cache is built from. A candidate whose lock differs from the judge's never uses it (the remote
//! app leaves this environment variable unset), and `Cache::open` refuses a directory whose own lock, toolchain,
//! builder version or key does not match.
//!
//! The cache is read-only to the unprivileged user every candidate process runs as. `open` walks every entry and
//! refuses a symlink or anything that user could write (its uid, its group with a write bit, or world-write), so a
//! candidate cannot poison an entry that a later gate will trust.

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

/// The environment variable the remote app sets to the cache directory of the current gate. Local gates never set it.
pub const ENV: &str = "ENGINE_GATE_DEP_CACHE";

/// Changing how the cache is built changes this string, which changes every key.
pub const BUILDER: &str = "f61-1";

const LOCK: &str = "Cargo.lock";
const RUSTC: &str = "rustc-version";
const BUILDER_FILE: &str = "builder";
const READY: &str = "READY";

fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
    })
}

/// The cache key: the judge's lock text, its rustc version and the builder version, in that order.
pub fn key(lock: &str, rustc: &str) -> String {
    let mut text = String::with_capacity(lock.len() + rustc.len() + BUILDER.len() + 2);
    text.push_str(lock);
    text.push('\0');
    text.push_str(rustc);
    text.push('\0');
    text.push_str(BUILDER);
    format!("{:016x}", fnv1a(text.as_bytes()))
}

/// A validated, read-only cache directory.
#[derive(Debug)]
pub struct Cache {
    root: PathBuf,
    lock: String,
}

fn regular(path: &Path, what: &str) -> Result<Vec<u8>, String> {
    let meta = fs::symlink_metadata(path).map_err(|e| format!("{what}: {e}"))?;
    if !meta.file_type().is_file() {
        return Err(format!("{what}: not a regular file"));
    }
    fs::read(path).map_err(|e| format!("{what}: {e}"))
}

fn text(path: &Path, what: &str) -> Result<String, String> {
    String::from_utf8(regular(path, what)?).map_err(|_| format!("{what}: not UTF-8"))
}

/// Whether `meta` is an entry `(uid, gid)` could write, directly or by owning it and changing its mode.
fn writable_by(meta: &fs::Metadata, uid: u32, gid: u32) -> bool {
    let mode = meta.permissions().mode();
    meta.uid() == uid || (meta.gid() == gid && mode & 0o020 != 0) || mode & 0o002 != 0
}

fn walk(dir: &Path, child: Option<(u32, u32)>) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for entry in entries {
        let path = entry.map_err(|e| e.to_string())?.path();
        let meta = fs::symlink_metadata(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        if meta.file_type().is_symlink() {
            return Err(format!(
                "{}: symlink in the dependency cache",
                path.display()
            ));
        }
        if let Some((uid, gid)) = child
            && writable_by(&meta, uid, gid)
        {
            return Err(format!(
                "{}: the dependency cache is writable by the gate user",
                path.display()
            ));
        }
        if meta.is_dir() {
            walk(&path, child)?;
        } else if !meta.is_file() {
            return Err(format!("{}: not a file or directory", path.display()));
        }
    }
    Ok(())
}

impl Cache {
    /// Opens and validates the cache at `root`. `child` is the unprivileged `(uid, gid)` every candidate process
    /// runs as in the remote container; with it, any entry that user could write fails the whole cache closed.
    pub fn open(root: &Path, child: Option<(u32, u32)>) -> Result<Cache, String> {
        let meta = fs::symlink_metadata(root).map_err(|e| format!("{}: {e}", root.display()))?;
        if !meta.is_dir() || meta.file_type().is_symlink() {
            return Err(format!("{}: not a real directory", root.display()));
        }
        let lock = text(&root.join(LOCK), "the cache lock")?;
        let rustc = text(&root.join(RUSTC), "the cache rustc version")?;
        let builder = text(&root.join(BUILDER_FILE), "the cache builder version")?;
        if builder.trim() != BUILDER {
            return Err("the dependency cache was built by another builder".into());
        }
        let want = format!("deps-{}", key(&lock, &rustc));
        if root.file_name().and_then(|n| n.to_str()) != Some(want.as_str()) {
            return Err(
                "the dependency cache directory is not keyed by its lock and toolchain".into(),
            );
        }
        if !fs::symlink_metadata(root.join(READY)).is_ok_and(|m| m.is_file()) {
            return Err("the dependency cache has no READY marker".into());
        }
        let target = root.join("target");
        if !fs::symlink_metadata(&target).is_ok_and(|m| m.is_dir()) {
            return Err("the dependency cache has no target directory".into());
        }
        walk(root, child)?;
        Ok(Cache {
            root: root.to_path_buf(),
            lock,
        })
    }

    /// The trusted judge's `Cargo.lock` text this cache was built from.
    pub fn lock_text(&self) -> &str {
        &self.lock
    }

    /// The cache's target directory, the tree a seed copies.
    pub fn target(&self) -> PathBuf {
        self.root.join("target")
    }
}
