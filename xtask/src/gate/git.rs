use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};
use std::process::Command;

pub fn git(repo: &Path, args: &[&str]) -> Result<String> {
    Ok(String::from_utf8_lossy(&git_bytes(repo, args)?).into_owned())
}

/// Raw stdout, for callers that must not accept lossy text.
pub fn git_bytes(repo: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let mut cmd = Command::new("git");
    // A leaked GIT_DIR, GIT_WORK_TREE or GIT_INDEX_FILE would point every gate git call at another repository.
    crate::gate::env::scrub(&mut cmd);
    // No replace objects, system or global config: what the gate reads is the object store as committed.
    cmd.env("GIT_NO_REPLACE_OBJECTS", "1")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null");
    let out = cmd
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

/// The `^{tree}` of each commit, to notice a repository changed under the gate.
pub fn trees(repo: &Path, shas: &[&str]) -> Result<Vec<String>> {
    let spec = |s: &&str| format!("{s}^{{tree}}");
    shas.iter()
        .map(|s| Ok(git(repo, &["rev-parse", &spec(s)])?.trim().to_string()))
        .collect()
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

#[derive(Default)]
pub struct Entry {
    pub path: PathBuf,
    pub head: String,
    pub detached: bool,
    pub branch: bool,
    pub locked: bool,
}

pub fn list_worktrees(root: &Path) -> Result<Vec<Entry>> {
    let mut out: Vec<Entry> = Vec::new();
    for line in git(root, &["worktree", "list", "--porcelain"])?.lines() {
        if let Some(p) = line.strip_prefix("worktree ") {
            out.push(Entry {
                path: p.into(),
                ..Entry::default()
            });
        } else if let Some(e) = out.last_mut() {
            match line {
                "detached" => e.detached = true,
                l if l.starts_with("HEAD ") => e.head = l[5..].into(),
                l if l.starts_with("branch ") => e.branch = true,
                l if l.starts_with("locked") => e.locked = true,
                _ => {}
            }
        }
    }
    Ok(out)
}

fn canon(p: &Path) -> PathBuf {
    p.canonicalize().unwrap_or_else(|_| p.to_path_buf())
}

/// Fails unless `path` is a registered, detached, clean checkout of `sha`. Never deletes anything.
pub fn verify_checkout(repo: &Path, path: &Path, sha: &str) -> Result<()> {
    let root = main_root(repo)?;
    let sha = resolve(&root, sha)?;
    let want = canon(path);
    let entries = list_worktrees(&root)?;
    let entry = entries.iter().find(|e| canon(&e.path) == want);
    let registered = entry.is_some_and(|e| e.detached && !e.branch && e.head == sha);
    let at_sha = git(path, &["rev-parse", "HEAD"]).is_ok_and(|h| h.trim() == sha);
    let status = git(path, &["status", "--porcelain", "--untracked-files=all"]);
    if registered && at_sha && status.as_ref().is_ok_and(|s| s.trim().is_empty()) {
        return Ok(());
    }
    bail!(
        "gate worktree {0} is not a clean checkout of {sha}; inspect it, then `git worktree remove --force {0}`, or `rm -rf {0}` if it is not registered",
        path.display()
    )
}

pub fn worktree(repo: &Path, sha: &str) -> Result<PathBuf> {
    let root = main_root(repo)?;
    let path = root.join(".worktrees").join(format!("gate-{}", &sha[..12]));
    if path.exists() {
        verify_checkout(repo, &path, sha)?;
    } else {
        let p = path.to_string_lossy().into_owned();
        git(&root, &["worktree", "add", "-f", "--detach", &p, sha])?;
    }
    Ok(path)
}

/// How the resolved `parent` relates to the resolved `candidate`, for the report. Only the candidate's actual first
/// parent is accepted (a local branch ref is movable by anyone, so it is no trust anchor); any other parent is an
/// error unless a reviewer passed `--allow-foreign-parent`.
pub fn parent_relation(
    repo: &Path,
    parent: &str,
    candidate: &str,
    allow_foreign: bool,
) -> Result<String, String> {
    if resolve(repo, &format!("{candidate}^1")).ok().as_deref() == Some(parent) {
        return Ok(format!("parent {parent}: first parent"));
    }
    let why = format!(
        "parent is not an ancestor of the candidate: {parent} is not the first parent of {candidate}"
    );
    match allow_foreign {
        true => Ok(format!(
            "parent {parent}: foreign, overridden by --allow-foreign-parent ({why})"
        )),
        false => Err(why),
    }
}
