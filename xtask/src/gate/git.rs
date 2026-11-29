use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};
use std::process::Command;

pub fn git(repo: &Path, args: &[&str]) -> Result<String> {
    Ok(String::from_utf8_lossy(&git_bytes(repo, args)?).into_owned())
}

/// Raw stdout, for callers that must not accept lossy text.
pub fn git_bytes(repo: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let out = Command::new("git")
        .current_dir(repo)
        .args(["-c", "core.quotepath=false"])
        .args(args)
        .output()
        .context("failed to run git")?;
    if !out.status.success() {
        bail!(
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(out.stdout)
}

pub fn resolve(repo: &Path, rev: &str) -> Result<String> {
    let spec = format!("{rev}^{{commit}}");
    Ok(git(repo, &["rev-parse", "--verify", &spec])?.trim().into())
}

// The main repository root: the parent of the common git directory, the same from any worktree.
pub fn main_root(repo: &Path) -> Result<PathBuf> {
    let common = git(
        repo,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )?;
    let root = Path::new(common.trim()).parent();
    Ok(root.context("git common dir has no parent")?.into())
}

pub fn worktree(repo: &Path, sha: &str) -> Result<PathBuf> {
    let root = main_root(repo)?;
    let path = root.join(".worktrees").join(format!("gate-{}", &sha[..12]));
    if !path.exists() {
        let p = path.to_string_lossy().into_owned();
        git(&root, &["worktree", "add", "-f", "--detach", &p, sha])?;
    }
    Ok(path)
}
