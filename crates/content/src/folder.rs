//! Loading a pack folder (contract rule 8). Not built for wasm32, which has no filesystem.

use crate::pack::Builder;
use crate::prelude::*;
use crate::{ContentError, Limits, LogicalPath, Pack, PackManifest};
use std::fs;
use std::path::Path;
use std::sync::Arc;

fn io(path: &Path, e: std::io::Error) -> ContentError {
    ContentError::Io {
        path: path.display().to_string(),
        problem: e.to_string(),
    }
}

/// Whether the open file is the regular file `checked` described: on Unix the same device and inode, so a file
/// swapped for a link, a pipe or another file between the check and the open is refused.
fn same_file(open: &fs::Metadata, checked: &fs::Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        open.is_file() && open.dev() == checked.dev() && open.ino() == checked.ino()
    }
    #[cfg(not(unix))]
    {
        open.is_file() && checked.is_file()
    }
}

/// Reads at most `limit` bytes of the regular file at `path` that `checked` describes; more is `TooLarge` (it may have
/// grown since its size was checked).
fn read_capped(
    path: &Path,
    checked: &fs::Metadata,
    limit: u64,
    label: &str,
) -> Result<Vec<u8>, ContentError> {
    use std::io::Read;
    let file = fs::File::open(path).map_err(|e| io(path, e))?;
    let open = file.metadata().map_err(|e| io(path, e))?;
    if !same_file(&open, checked) {
        return Err(ContentError::Symlink {
            path: path.display().to_string(),
        });
    }
    let mut out = Vec::new();
    file.take(limit.saturating_add(1))
        .read_to_end(&mut out)
        .map_err(|e| io(path, e))?;
    if out.len() as u64 > limit {
        return Err(ContentError::TooLarge {
            what: label.to_string(),
            limit,
        });
    }
    Ok(out)
}

impl Pack {
    /// Loads the pack folder `dir`: `pack.json` at its root and every other file at its logical path. Links are refused
    /// at any depth, names starting with `.` are skipped with everything under them, and limits are checked before
    /// each file is read.
    ///
    /// The folder is trusted not to change while it loads. Each entry is checked before it is read, and on Unix a
    /// file must still be the one that was checked when it is opened, but someone who can write the folder at the
    /// same time could swap a checked subfolder for a link between the check and the read, and on Windows a checked
    /// file for another. Load folders only the player or the game controls; take a pack from anywhere else as an
    /// `.lpak`, which is read from memory.
    pub fn from_folder(dir: &Path, limits: &Limits) -> Result<Pack, ContentError> {
        let name = dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let root = fs::symlink_metadata(dir).map_err(|e| io(dir, e))?;
        if root.file_type().is_symlink() {
            return Err(ContentError::Symlink {
                path: dir.display().to_string(),
            });
        }
        let manifest_path = dir.join("pack.json");
        let meta = fs::symlink_metadata(&manifest_path).map_err(|e| io(&manifest_path, e))?;
        if !meta.file_type().is_file() {
            return Err(ContentError::Symlink {
                path: manifest_path.display().to_string(),
            });
        }
        let label = format!("pack {name}: pack.json");
        let text = read_capped(
            &manifest_path,
            &meta,
            u64::from(limits.manifest_bytes),
            &label,
        )?;
        let manifest = PackManifest::parse(&text, &name, limits)?;
        let mut builder = Builder::new(&manifest.id, limits);
        let mut entries = 0u32;
        walk(dir, "", 0, &mut entries, &mut builder)?;
        builder.finish(manifest)
    }
}

fn walk(
    dir: &Path,
    prefix: &str,
    depth: usize,
    entries: &mut u32,
    builder: &mut Builder,
) -> Result<(), ContentError> {
    let mut names: Vec<String> = Vec::new();
    for entry in fs::read_dir(dir).map_err(|e| io(dir, e))? {
        let entry = entry.map_err(|e| io(dir, e))?;
        *entries += 1;
        if *entries > builder.limits().entries {
            return Err(ContentError::TooLarge {
                what: format!("the entries of folder {}", dir.display()),
                limit: u64::from(builder.limits().entries),
            });
        }
        let name = entry
            .file_name()
            .into_string()
            .map_err(|n| ContentError::Path {
                path: format!("{prefix}{}", n.to_string_lossy()),
                problem: "the name is not valid UTF-8".into(),
            })?;
        if !(name.starts_with('.') || depth == 0 && name == "pack.json") {
            names.push(name);
        }
    }
    names.sort();
    for name in names {
        let logical = format!("{prefix}{name}");
        let full = dir.join(&name);
        let meta = fs::symlink_metadata(&full).map_err(|e| io(&full, e))?;
        let kind = meta.file_type();
        if kind.is_symlink() {
            return Err(ContentError::Symlink { path: logical });
        }
        if kind.is_dir() {
            if depth + 1 >= crate::path::MAX_COMPONENTS {
                return Err(ContentError::Path {
                    path: logical,
                    problem: "folders nest too deep".into(),
                });
            }
            LogicalPath::new(&format!("{logical}/x"))?;
            walk(&full, &format!("{logical}/"), depth + 1, entries, builder)?;
        } else if kind.is_file() {
            let path = LogicalPath::new(&logical)?;
            builder.admit(&path, meta.len())?;
            let bytes = read_capped(&full, &meta, meta.len(), &format!("pack file {logical}"))?;
            builder.add(path, Arc::from(bytes))?;
        } else {
            return Err(ContentError::Path {
                path: logical,
                problem: "is not a regular file or folder".into(),
            });
        }
    }
    Ok(())
}
