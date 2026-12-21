//! Where a generated wrapper crate takes the engine from. It must be exactly where the game does: another place, even
//! at the same commit, is another copy of the engine to the compiler.

use anyhow::{Context, Result};

/// The keys that name a place in a manifest's dependency line, such as `git = "..", rev = ".."`. `source` is what
/// `cargo metadata` gives for the engine's crate, or `None` for one used by path, which is then `path`.
pub fn keys(source: Option<&str>, path: &str) -> Result<String> {
    let Some(source) = source else {
        return Ok(format!("path = {path:?}"));
    };
    let git = source.strip_prefix("git+").with_context(|| {
        format!("cannot take the engine from {source}; use linterna from git or a path")
    })?;
    let git = git.split('#').next().unwrap_or(git);
    let Some((url, query)) = git.split_once('?') else {
        return Ok(format!("git = {git:?}"));
    };
    let (key, value) = query
        .split_once('=')
        .context("a git source without a pin")?;
    Ok(format!(
        "git = {url:?}, {key} = {:?}",
        value.replace("%2F", "/")
    ))
}
