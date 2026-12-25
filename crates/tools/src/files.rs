//! Small files another process may have written (contract rules 20 and 21): their size is checked before they are read, no
//! link is followed, and each is written whole, to a temporary file that is then renamed.

use std::fs::{self, File, Metadata};
use std::hash::{BuildHasher, Hasher, RandomState};
use std::io::{self, Error, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

fn refused(why: impl Into<String>) -> Error {
    Error::new(ErrorKind::InvalidData, why.into())
}

/// The text of the plain file at `path`, unless it is over `limit` bytes.
pub(crate) fn read(path: &Path, limit: usize) -> io::Result<String> {
    let found = fs::symlink_metadata(path)?;
    let plain = || refused("is not a plain file");
    if !found.is_file() {
        return Err(plain());
    }
    let over = || refused(format!("is over {limit} bytes"));
    if found.len() > limit as u64 {
        return Err(over());
    }
    let file = File::open(path)?;
    // A link may have been put there since.
    if !same(&found, &file.metadata()?) {
        return Err(plain());
    }
    let mut text = String::new();
    file.take(limit as u64 + 1).read_to_string(&mut text)?;
    if text.len() > limit {
        return Err(over());
    }
    Ok(text)
}

#[cfg(unix)]
fn same(a: &Metadata, b: &Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    (a.dev(), a.ino()) == (b.dev(), b.ino())
}

#[cfg(not(unix))]
fn same(_: &Metadata, b: &Metadata) -> bool {
    b.is_file()
}

/// Puts a file with `text` at `path` in one step, in place of the file or link there. It is not synced to the disk.
pub(crate) fn write(path: &Path, text: &str) -> io::Result<()> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let temp = path.with_file_name(format!("{name}.{}.tmp", token()));
    let written = File::create_new(&temp)
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .and_then(|()| fs::rename(&temp, path));
    if written.is_err() {
        let _ = fs::remove_file(&temp);
    }
    written
}

/// The folder `parts` lead to from `dir`. With `make`, those missing are made. None of them may be a link.
pub(crate) fn folder(dir: &Path, parts: &[&str], make: bool) -> io::Result<PathBuf> {
    let mut path = dir.to_path_buf();
    if make {
        fs::create_dir_all(dir)?;
    }
    for part in parts {
        path.push(part);
        if make {
            fs::create_dir(&path).or_else(|e| match e.kind() {
                ErrorKind::AlreadyExists => Ok(()),
                _ => Err(e),
            })?;
        }
        if !fs::symlink_metadata(&path)?.is_dir() {
            return Err(refused(format!("{part} is not a plain folder")));
        }
    }
    Ok(path)
}

/// Eight hexadecimal digits, different each time. Each `RandomState` has keys of its own.
pub(crate) fn token() -> String {
    let hash = RandomState::new().build_hasher().finish();
    format!("{:08x}", hash as u32)
}

/// Replaces the text of the file at `path`, read as `was`, with `new` in one step that is synced to the disk, and gives the
/// time the file then has. An error, as when it no longer says `was` or may not be written, leaves it as it is.
pub fn replace(path: &Path, was: &str, new: &str) -> io::Result<SystemTime> {
    // Where the path is a link, the file it leads to is replaced and not the link.
    let path = &fs::canonicalize(path)?;
    let mode = fs::metadata(path)?.permissions();
    if mode.readonly() {
        let why = "the file is read-only";
        return Err(Error::new(ErrorKind::PermissionDenied, why));
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let temp = path.with_file_name(format!("{name}.{}.tmp", token()));
    let replaced = File::create_new(&temp).and_then(|mut file| {
        file.write_all(new.as_bytes())?;
        file.set_permissions(mode)?;
        file.sync_all()?;
        let time = file.metadata()?.modified()?;
        if fs::read(path)? != was.as_bytes() {
            return Err(refused("the file changed while it was being written"));
        }
        fs::rename(&temp, path).map(|()| time)
    });
    if replaced.is_err() {
        let _ = fs::remove_file(&temp);
    }
    replaced
}
