//! Where commands may read and write files, and how a replay is written without leaving a partial file.

use crate::{AgentError, ErrorCode};
use std::path::{Path, PathBuf};

fn path_error(message: String, valid: Vec<String>) -> AgentError {
    AgentError {
        code: ErrorCode::Path,
        message,
        valid,
    }
}

/// The capture directory used when a capture names none: `linterna-captures` in the temp directory.
pub fn default_capture_dir() -> PathBuf {
    std::env::temp_dir().join("linterna-captures")
}

/// The directories command paths may resolve into: a root, and the default capture directory.
#[derive(Clone, Debug)]
pub struct FileRoot {
    allowed: [PathBuf; 2],
}

impl FileRoot {
    /// Allows `root` (which must exist) and the default capture directory.
    pub fn new(root: &Path) -> Result<FileRoot, AgentError> {
        let root = root.canonicalize().map_err(|e| {
            let message = format!("the file root {} cannot be used: {e}", root.display());
            path_error(message, Vec::new())
        })?;
        let captures =
            canonical_ancestor(&default_capture_dir()).unwrap_or_else(default_capture_dir);
        Ok(FileRoot {
            allowed: [root, captures],
        })
    }

    /// The root that relative paths resolve against.
    pub fn root(&self) -> &Path {
        &self.allowed[0]
    }

    /// Resolves `path` against the root: its deepest existing ancestor is canonicalized (so symlinks are followed),
    /// as is the file itself if it exists, and the result must lie inside the root or the capture directory. A `..`
    /// below a directory that does not exist cannot be checked, so it is refused too.
    pub fn resolve(&self, path: &Path) -> Result<PathBuf, AgentError> {
        let resolved = canonical_ancestor(&self.root().join(path));
        if let Some(p) = resolved.filter(|p| self.allowed.iter().any(|dir| p.starts_with(dir))) {
            return Ok(p);
        }
        let dirs: Vec<String> = self
            .allowed
            .iter()
            .map(|d| d.display().to_string())
            .collect();
        let message = format!(
            "path {} is outside the allowed directories: the file root {} and the capture directory {}",
            path.display(),
            dirs[0],
            dirs[1]
        );
        Err(path_error(message, dirs))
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

/// Writes `text` to `path` through a temporary file in the same directory and a rename, so a failure never leaves
/// a truncated file. `path` must end in `.json`, and an existing file there must already be a game replay.
pub fn write_replay(path: &Path, text: &str) -> Result<(), AgentError> {
    if path.extension().is_none_or(|e| e != "json") {
        let message = format!("save writes only .json files, not {}", path.display());
        return Err(path_error(message, Vec::new()));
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
            return Err(path_error(message, Vec::new()));
        }
    }
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy())
        .unwrap_or_default();
    let temp = path.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
    let written = std::fs::write(&temp, text).and_then(|()| std::fs::rename(&temp, path));
    written.map_err(|e| {
        let _ = std::fs::remove_file(&temp);
        AgentError {
            code: ErrorCode::Io,
            message: format!("cannot write {}: {e}", path.display()),
            valid: Vec::new(),
        }
    })
}
