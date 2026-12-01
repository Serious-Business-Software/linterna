//! Where commands may read and write files, and how files are written without leaving a partial one or following
//! a planted temporary file.

use crate::{AgentError, ErrorCode};
use std::io::Write;
use std::path::{Path, PathBuf};

/// Where a capture goes when it names no directory, relative to the file root (or to the current directory for an
/// engine without one).
pub const CAPTURE_DIR: &str = ".linterna/captures";

/// The one directory command paths may resolve into.
#[derive(Clone, Debug)]
pub struct FileRoot {
    root: PathBuf,
}

impl FileRoot {
    /// A root at `root`, which must exist.
    pub fn new(root: &Path) -> Result<FileRoot, AgentError> {
        let root = root.canonicalize().map_err(|e| AgentError {
            code: ErrorCode::Path,
            message: format!("the file root {} cannot be used: {e}", root.display()),
            valid: Vec::new(),
        })?;
        Ok(FileRoot { root })
    }

    /// The root that relative paths resolve against.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Resolves `path` against the root: its deepest existing ancestor is canonicalized (so `..` and symlinks are
    /// followed), as is the file itself if it exists, and the result must lie inside the root. A `..` below a
    /// directory that does not exist cannot be checked, so it is refused too.
    pub fn resolve(&self, path: &Path) -> Result<PathBuf, AgentError> {
        let resolved = canonical_ancestor(&self.root.join(path));
        if let Some(p) = resolved.filter(|p| p.starts_with(&self.root)) {
            return Ok(p);
        }
        let root = self.root.display().to_string();
        Err(AgentError {
            code: ErrorCode::Path,
            message: format!("path {} is outside the file root {root}", path.display()),
            valid: vec![root],
        })
    }
}

/// `path` with its deepest existing ancestor canonicalized and the missing rest appended, or `None` when no ancestor
/// exists or a missing part ends in `..`.
fn canonical_ancestor(path: &Path) -> Option<PathBuf> {
    let mut existing = path;
    let mut rest = Vec::new();
    loop {
        if let Ok(mut out) = existing.canonicalize() {
            out.extend(rest.iter().rev());
            return Some(out);
        }
        rest.push(existing.file_name()?);
        existing = existing.parent()?;
    }
}

fn io_error(what: &str, path: &Path, e: std::io::Error) -> AgentError {
    AgentError {
        code: ErrorCode::Io,
        message: format!("cannot {what} {}: {e}", path.display()),
        valid: Vec::new(),
    }
}

/// Writes `text` to `path`, which must end in `.json`; an existing file there must already be a game replay.
pub fn write_replay(path: &Path, text: &str) -> Result<(), AgentError> {
    let refuse = |message: String| AgentError {
        code: ErrorCode::Path,
        message,
        valid: Vec::new(),
    };
    if path.extension().is_none_or(|e| e != "json") {
        return Err(refuse(format!(
            "save writes only .json files, not {}",
            path.display()
        )));
    }
    if path.exists() {
        let replay = std::fs::read_to_string(path)
            .ok()
            .and_then(|t| serde_json::from_str::<game::replay::GameReplay>(&t).ok());
        if replay.is_none() {
            let message = format!(
                "refusing to overwrite {}: it is not a game replay",
                path.display()
            );
            return Err(refuse(message));
        }
    }
    write_new(path, text.as_bytes())
}

/// Writes `bytes` to `path` through a temporary file beside it and a rename, so a failure never leaves a truncated
/// file. The temporary file is created with `create_new`, so one that already exists (a planted file or symlink) is
/// an error and is never followed.
pub fn write_new(path: &Path, bytes: &[u8]) -> Result<(), AgentError> {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy())
        .unwrap_or_default();
    let temp = path.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .map_err(|e| io_error("write", path, e))?;
    let written = file
        .write_all(bytes)
        .and_then(|()| file.sync_all())
        .and_then(|()| std::fs::rename(&temp, path));
    written.map_err(|e| {
        let _ = std::fs::remove_file(&temp);
        io_error("write", path, e)
    })
}

/// Creates the directory a capture goes into, with any missing parents, owner-only (mode 0700 on Unix).
pub fn prepare_capture_dir(dir: &Path) -> Result<(), AgentError> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(dir).map_err(|e| io_error("create", dir, e))
}
