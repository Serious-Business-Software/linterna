//! Disk hygiene for the gate: prune its own leftover worktrees and refuse to start when disk is low.

use super::git::{Entry, git, list_worktrees};
use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};
use std::process::Command;

/// The gate needs at least 10 GiB free (each gate worktree builds its own `target/`, about 1 GB).
pub const MIN_FREE_KIB: u64 = 10 * 1024 * 1024;

/// Free KiB from `df -Pk` output: the 4th column of line 2. Zero is a valid (low) reading.
pub fn parse_df_kib(df_output: &str) -> Result<u64> {
    let line = df_output
        .lines()
        .nth(1)
        .context("df output has no data line")?;
    let field = line
        .split_whitespace()
        .nth(3)
        .context("df line has no 4th column")?;
    field
        .parse()
        .with_context(|| format!("df free column {field:?} is not a number"))
}

/// Like `parse_df_kib`, but zero is an error, never a silent answer.
pub fn parse_df_free_kib(df_output: &str) -> Result<u64> {
    match parse_df_kib(df_output)? {
        0 => bail!("df reports 0 KiB free; refusing to treat that as a reading"),
        kib => Ok(kib),
    }
}

fn df_kib(path: &Path) -> Result<u64> {
    let out = Command::new("df")
        .args(["-Pk"])
        .arg(path)
        .output()
        .context("failed to run df")?;
    if !out.status.success() {
        bail!("df failed: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    parse_df_kib(&String::from_utf8_lossy(&out.stdout))
}

/// Free KiB on the filesystem holding `path` (zero is an error).
pub fn free_kib(path: &Path) -> Result<u64> {
    match df_kib(path)? {
        0 => bail!("df reports 0 KiB free"),
        kib => Ok(kib),
    }
}

fn is_gate_name(name: &str) -> bool {
    let hash = name
        .strip_prefix("gate-answer-")
        .or_else(|| name.strip_prefix("gate-"));
    hash.is_some_and(|h| h.len() == 12 && h.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
}

fn canon(p: &Path) -> PathBuf {
    p.canonicalize().unwrap_or_else(|_| p.to_path_buf())
}

/// Registered worktrees directly under `<main_root>/.worktrees/` named `gate-` (or `gate-answer-`) plus 12 lowercase hex characters.
pub fn gate_worktrees(main_root: &Path) -> Result<Vec<PathBuf>> {
    Ok(gate_entries(main_root)?
        .into_iter()
        .map(|e| canon(&e.path))
        .collect())
}

fn gate_entries(main_root: &Path) -> Result<Vec<Entry>> {
    let dir = canon(&main_root.join(".worktrees"));
    let named = |p: &PathBuf| {
        p.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(is_gate_name)
    };
    let mut found = list_worktrees(main_root)?;
    found.retain(|e| canon(&e.path).parent() == Some(dir.as_path()) && named(&canon(&e.path)));
    Ok(found)
}

pub fn prune_gate_worktrees(main_root: &Path, keep: &[PathBuf]) -> Result<usize> {
    prune_gate_worktrees_from(main_root, keep, &std::env::current_dir()?)
}

/// Removes gate worktrees except those in `keep`, the main checkout, the one containing `cwd`, and any on a
/// branch or locked. Never forces: git refuses to remove a worktree with modified or untracked files, and that is
/// printed and skipped. Only `gate-answer-*` (built dirty by design) is forced. Returns how many were removed.
pub fn prune_gate_worktrees_from(main_root: &Path, keep: &[PathBuf], cwd: &Path) -> Result<usize> {
    let mut keep: Vec<PathBuf> = keep.iter().map(|p| canon(p)).collect();
    keep.extend([canon(main_root), canon(cwd)]);
    let mut removed = 0;
    for e in gate_entries(main_root)? {
        let path = canon(&e.path);
        if keep.iter().any(|k| k.starts_with(&path)) || e.branch || e.locked {
            continue;
        }
        let answer = path
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with("gate-answer-"));
        let mut args = vec!["worktree", "remove"];
        args.extend(answer.then_some("--force"));
        let target = e.path.to_string_lossy();
        args.push(&target);
        match git(main_root, &args) {
            Ok(_) => removed += 1,
            Err(err) => println!("could not remove {}: {err:#}", path.display()),
        }
    }
    if let Err(e) = git(main_root, &["worktree", "prune"]) {
        println!("git worktree prune failed: {e:#}");
    }
    if removed > 0 {
        println!("pruned {removed} gate worktree(s)");
    }
    Ok(removed)
}

/// Before any worktree exists: if disk is low (zero counts), prune every unprotected gate worktree, then fail if still low.
pub fn guard_free_disk(main_root: &Path) -> Result<()> {
    if df_kib(main_root)? >= MIN_FREE_KIB {
        return Ok(());
    }
    prune_gate_worktrees(main_root, &[])?;
    let free = df_kib(main_root)?;
    if free < MIN_FREE_KIB {
        bail!(
            "not enough free disk: {} GiB free, the gate needs at least 10 GiB",
            free / (1024 * 1024)
        );
    }
    Ok(())
}
