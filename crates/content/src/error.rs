//! Everything that can go wrong loading content (contract rules 4 and 31 and the error behavior table).

use crate::prelude::*;

/// A content failure. Its message names the pack (by id when known, else its file name), the logical path and the
/// problem, so a host can show it as it is.
#[derive(thiserror::Error, Clone, Debug, PartialEq, Eq)]
pub enum ContentError {
    #[error("bad path {path:?}: {problem}")]
    Path { path: String, problem: String },
    #[error("pack {pack}: pack.json: {problem}")]
    Manifest { pack: String, problem: String },
    #[error("not a valid .lpak file: {problem}")]
    Container { problem: String },
    #[error("{what} is larger than the limit of {limit}")]
    TooLarge { what: String, limit: u64 },
    #[error("{path}: the data does not match its SHA-256 digest")]
    Hash { path: String },
    #[error("{path}: {problem}")]
    Io { path: String, problem: String },
    #[error("{path} is a symbolic link; packs may not contain links")]
    Symlink { path: String },
    #[error("content set: {problem}")]
    Set { problem: String },
    #[error("pack {pack}: {path}: {problem}")]
    Parse {
        pack: String,
        path: String,
        problem: String,
    },
}
