//! Keeps the slow parts of `cargo xtask docs` from being done twice: cargo builds go to one folder of the
//! repository, and a check that passed is remembered for that commit and those pages.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Command;

/// `target/docs-check` in the main checkout that `tree` belongs to, also when `tree` is a scratch worktree.
fn cache_dir(tree: &Path) -> Option<PathBuf> {
    let common = git(
        tree,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )?;
    Some(Path::new(&common).parent()?.join("target/docs-check"))
}

/// Where the check's own cargo builds go: `CARGO_TARGET_DIR` when set, else the cache folder. `None` outside git.
pub fn build_dir(tree: &Path) -> Option<PathBuf> {
    let cache = cache_dir(tree)?;
    Some(std::env::var_os("CARGO_TARGET_DIR").map_or(cache, PathBuf::from))
}

fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .current_dir(dir)
        .args(args)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_COMMON_DIR")
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// The file that says the pages in `site` passed against the commit checked out in `tree`.
fn marker(site: &Path, tree: &Path) -> Option<PathBuf> {
    let commit = git(tree, &["rev-parse", "HEAD"])?;
    let mut hash = DefaultHasher::new();
    for page in crate::docs::read_pages(site) {
        (page.rel, page.text).hash(&mut hash);
    }
    Some(cache_dir(tree)?.join(format!("passed/{commit}-{:016x}", hash.finish())))
}

pub fn passed(site: &Path, tree: &Path) -> bool {
    marker(site, tree).is_some_and(|m| m.exists())
}

/// Best effort: a pass that cannot be written down is only checked again.
pub fn record_pass(site: &Path, tree: &Path) {
    if let Some(m) = marker(site, tree)
        && let Some(dir) = m.parent()
        && std::fs::create_dir_all(dir).is_ok()
    {
        let _ = std::fs::write(m, "");
    }
}
