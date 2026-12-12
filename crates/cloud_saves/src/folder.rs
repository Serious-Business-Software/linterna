//! A backend in a folder on this machine or a network share. Each stored version of a slot is one file,
//! `<game>/<slot>.<version>.json`, holding a line of metadata and then the save's bytes, so the two are written
//! together; `<game>/<slot>.current` names the slot's current version and is replaced by a rename. A conditional
//! write holds `<game>/<slot>.lock`, made only if absent; a lock whose file the file system dates more than
//! [`STALE_LOCK`] ago is taken to be a crashed writer's and removed.

use crate::{Capabilities, CloudBackend, CloudError, Expect, RemoteSlot, SlotMeta, Version};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// How old a lock file must be before another writer removes it.
pub const STALE_LOCK: Duration = Duration::from_secs(30);

/// How long a write waits for another writer's lock before giving up as `Unavailable`.
const LOCK_WAIT: Duration = Duration::from_secs(1);

/// Slots in a folder. Clones and other `FolderBackend`s on the same folder act as other devices.
#[derive(Clone, Debug)]
pub struct FolderBackend {
    root: PathBuf,
    locks: bool,
}

impl FolderBackend {
    /// A folder on this machine or a network share, with conditional writes.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        FolderBackend {
            root: root.into(),
            locks: true,
        }
    }

    /// A folder that a file-sync tool (such as Dropbox or Syncthing) copies between machines. A lock file means
    /// nothing across such tools, so this reports no conditional writes, and sync keeps a copy of every save it
    /// replaces.
    pub fn synced(root: impl Into<PathBuf>) -> Self {
        FolderBackend {
            root: root.into(),
            locks: false,
        }
    }

    fn dir(&self, game: &str) -> Result<PathBuf, CloudError> {
        Ok(self.root.join(plain(game)?))
    }

    fn current(&self, game: &str, slot: &str) -> Result<Option<(RemoteSlot, Vec<u8>)>, CloudError> {
        let dir = self.dir(game)?;
        let pointer = dir.join(format!("{}.current", plain(slot)?));
        let version = match fs::read_to_string(&pointer) {
            Ok(version) => version.trim().to_owned(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(io(e)),
        };
        let file = fs::read(dir.join(format!("{slot}.{}.json", plain(&version)?))).map_err(io)?;
        let at = file
            .iter()
            .position(|&b| b == b'\n')
            .ok_or_else(|| damaged(slot))?;
        let meta: SlotMeta = serde_json::from_slice(&file[..at]).map_err(|_| damaged(slot))?;
        let remote = RemoteSlot {
            slot: slot.to_owned(),
            version: Version(version),
            meta,
        };
        Ok(Some((remote, file[at + 1..].to_vec())))
    }

    /// Takes the slot's lock, or `None` when this backend uses no locks.
    fn lock(&self, game: &str, slot: &str) -> Result<Option<Lock>, CloudError> {
        if !self.locks {
            return Ok(None);
        }
        let dir = self.dir(game)?;
        fs::create_dir_all(&dir).map_err(io)?;
        let path = dir.join(format!("{}.lock", plain(slot)?));
        let start = std::time::Instant::now();
        loop {
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(_) => return Ok(Some(Lock(path))),
                Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => return Err(io(e)),
                Err(_) => {}
            }
            let modified = fs::metadata(&path).and_then(|m| m.modified());
            let age = modified.map(|at| SystemTime::now().duration_since(at).unwrap_or_default());
            if age.is_ok_and(|age| age > STALE_LOCK) {
                let _ = fs::remove_file(&path);
                continue;
            }
            if start.elapsed() > LOCK_WAIT {
                return Err(CloudError::Unavailable(format!(
                    "{slot} is locked by another writer"
                )));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

/// A held slot lock, released when dropped.
struct Lock(PathBuf);

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// `name`, if it is safe as part of a file name: ASCII letters, digits, `_` and `-`.
fn plain(name: &str) -> Result<&str, CloudError> {
    let ok = !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    ok.then_some(name)
        .ok_or_else(|| CloudError::Other(format!("{name:?} cannot name a file")))
}

fn io(e: std::io::Error) -> CloudError {
    CloudError::Unavailable(e.to_string())
}

fn damaged(slot: &str) -> CloudError {
    CloudError::Other(format!("the folder's copy of {slot} is damaged"))
}

/// A fresh version token: the time in nanoseconds, the process and a counter, so no two writes share one.
fn fresh_version() -> String {
    static COUNT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let n = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("{nanos:x}-{:x}-{n:x}", std::process::id())
}

/// Writes `bytes` to `path` through a flushed temporary file and a rename.
fn replace(path: &Path, bytes: &[u8]) -> Result<(), CloudError> {
    let temp = path.with_extension(format!("tmp-{}", fresh_version()));
    let written = fs::File::create(&temp).and_then(|mut f| {
        f.write_all(bytes)?;
        f.sync_all()
    });
    match written.and_then(|()| fs::rename(&temp, path)) {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = fs::remove_file(&temp);
            Err(io(e))
        }
    }
}

impl CloudBackend for FolderBackend {
    fn id(&self) -> String {
        let root = fs::canonicalize(&self.root).unwrap_or_else(|_| self.root.clone());
        format!("folder:{}", root.display())
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            conditional_writes: self.locks,
            max_bytes: None,
            max_slots: None,
        }
    }

    fn list(&mut self, game: &str) -> Result<Vec<RemoteSlot>, CloudError> {
        let entries = match fs::read_dir(self.dir(game)?) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(io(e)),
        };
        let mut slots = Vec::new();
        for entry in entries {
            let name = entry
                .map_err(io)?
                .file_name()
                .to_string_lossy()
                .into_owned();
            if let Some(slot) = name.strip_suffix(".current")
                && let Some((remote, _)) = self.current(game, slot)?
            {
                slots.push(remote);
            }
        }
        Ok(slots)
    }

    fn download(
        &mut self,
        game: &str,
        slot: &str,
    ) -> Result<Option<(RemoteSlot, Vec<u8>)>, CloudError> {
        self.current(game, slot)
    }

    fn upload(
        &mut self,
        game: &str,
        slot: &str,
        bytes: &[u8],
        meta: &SlotMeta,
        expect: &Expect,
    ) -> Result<RemoteSlot, CloudError> {
        let _lock = self.lock(game, slot)?;
        let current = self.current(game, slot)?.map(|(remote, _)| remote);
        let held = match (&current, expect) {
            (None, Expect::Absent) => true,
            (Some(cur), Expect::Version(v)) => cur.version == *v,
            _ => false,
        };
        if self.locks && !held {
            return Err(CloudError::Conflict { current });
        }
        let dir = self.dir(game)?;
        fs::create_dir_all(&dir).map_err(io)?;
        let version = fresh_version();
        let mut file = serde_json::to_vec(meta).map_err(|e| CloudError::Other(e.to_string()))?;
        file.push(b'\n');
        file.extend_from_slice(bytes);
        replace(&dir.join(format!("{}.{version}.json", plain(slot)?)), &file)?;
        replace(&dir.join(format!("{slot}.current")), version.as_bytes())?;
        if let Some(old) = current {
            let _ = fs::remove_file(dir.join(format!("{slot}.{}.json", old.version.0)));
        }
        Ok(RemoteSlot {
            slot: slot.to_owned(),
            version: Version(version),
            meta: meta.clone(),
        })
    }

    fn remove(&mut self, game: &str, slot: &str, expect: &Version) -> Result<(), CloudError> {
        let _lock = self.lock(game, slot)?;
        let current = self.current(game, slot)?.map(|(remote, _)| remote);
        match &current {
            Some(cur) if !cur.meta.tombstone => Err(CloudError::Other(format!(
                "{slot} holds a save, not a tombstone"
            ))),
            Some(cur) if !self.locks || cur.version == *expect => {
                let dir = self.dir(game)?;
                fs::remove_file(dir.join(format!("{slot}.current"))).map_err(io)?;
                let _ = fs::remove_file(dir.join(format!("{slot}.{}.json", cur.version.0)));
                Ok(())
            }
            _ => Err(CloudError::Conflict { current }),
        }
    }
}
