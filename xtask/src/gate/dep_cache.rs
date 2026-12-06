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

use std::ffi::OsStr;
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

/// The cache named by `value` (`None` means no cache), validated before use.
pub fn from_value(
    value: Option<&OsStr>,
    child: Option<(u32, u32)>,
) -> Result<Option<Cache>, String> {
    value
        .map(|value| Cache::open(Path::new(value), child))
        .transpose()
}

/// The cache named by `ENGINE_GATE_DEP_CACHE`, if any. A local gate leaves it unset.
pub fn from_env(child: Option<(u32, u32)>) -> Result<Option<Cache>, String> {
    from_value(std::env::var_os(ENV).as_deref(), child)
}

/// Every target a gate seeds before its checks start: the two worktrees' own targets, plus one distinct target per
/// job when the cached stage runs `static`, `red_green` and `tests` at the same time. Seeding all of them before any
/// worker starts is what keeps the cache read-only while the workers own their copies.
pub fn targets(parent: &Path, candidate: &Path, concurrent: bool) -> Vec<PathBuf> {
    let mut found = vec![parent.join("target"), candidate.join("target")];
    if concurrent {
        found.extend([
            candidate.join("target/static"),
            parent.join("target/red_green"),
            candidate.join("target/red_green"),
        ]);
    }
    found
}

fn copy_tree(source: &Path, destination: &Path, child: Option<(u32, u32)>) -> Result<(), String> {
    let meta = fs::symlink_metadata(source).map_err(|e| format!("{}: {e}", source.display()))?;
    if meta.file_type().is_symlink() {
        return Err(format!(
            "{}: symlink in the dependency cache",
            source.display()
        ));
    }
    if meta.is_dir() {
        fs::create_dir_all(destination).map_err(|e| format!("{}: {e}", destination.display()))?;
        for entry in fs::read_dir(source).map_err(|e| format!("{}: {e}", source.display()))? {
            let entry = entry.map_err(|e| e.to_string())?;
            copy_tree(&entry.path(), &destination.join(entry.file_name()), child)?;
        }
        let mode = (meta.permissions().mode() & 0o777) | 0o700;
        fs::set_permissions(destination, fs::Permissions::from_mode(mode))
            .map_err(|e| format!("{}: {e}", destination.display()))?;
    } else if meta.is_file() {
        fs::copy(source, destination).map_err(|e| format!("{}: {e}", destination.display()))?;
        let mode = (meta.permissions().mode() & 0o777) | 0o600;
        fs::set_permissions(destination, fs::Permissions::from_mode(mode))
            .map_err(|e| format!("{}: {e}", destination.display()))?;
    } else {
        return Err(format!("{}: not a file or directory", source.display()));
    }
    if let Some((uid, gid)) = child {
        std::os::unix::fs::chown(destination, Some(uid), Some(gid))
            .map_err(|e| format!("{}: {e}", destination.display()))?;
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
        if let Some((uid, gid)) = child
            && writable_by(&meta, uid, gid)
        {
            return Err(format!(
                "{}: the dependency cache is writable by the gate user",
                root.display()
            ));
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

    /// Whether this cache was built from `lock`.
    pub fn matches_lock(&self, lock: &str) -> bool {
        self.lock == lock
    }

    /// Clears `destination` and copies the cache's target tree into it. A symlinked destination is refused rather
    /// than followed; the cache itself is only read. With `child`, everything copied is owned by that user, because
    /// the seeded copy is scratch space a candidate build may write, while the cache stays root-owned and read-only.
    pub fn seed(&self, destination: &Path, child: Option<(u32, u32)>) -> Result<(), String> {
        match fs::symlink_metadata(destination) {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err(format!("{}: symlinked target", destination.display()));
            }
            Ok(meta) if meta.is_dir() => {
                fs::remove_dir_all(destination)
                    .map_err(|e| format!("{}: {e}", destination.display()))?;
            }
            Ok(_) => {
                return Err(format!(
                    "{}: target is not a directory",
                    destination.display()
                ));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("{}: {e}", destination.display())),
        }
        fs::create_dir_all(destination).map_err(|e| format!("{}: {e}", destination.display()))?;
        copy_tree(&self.target(), destination, child)
    }

    /// The cache's target directory, the tree a seed copies.
    pub fn target(&self) -> PathBuf {
        self.root.join("target")
    }
}
