//! Disk hygiene for the gate: prune its own leftover worktrees and refuse to start when disk is low.

use super::git::git;
use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};
use std::process::Command;

/// The gate needs at least 10 GiB free (each gate worktree builds its own `target/`, about 1 GB).
pub const MIN_FREE_KIB: u64 = 10 * 1024 * 1024;

/// Free KiB from `df -Pk` output: the 4th column of line 2. Zero is an error, never a silent answer.
pub fn parse_df_free_kib(df_output: &str) -> Result<u64> {
    let line = df_output
        .lines()
        .nth(1)
        .context("df output has no data line")?;
    let field = line
        .split_whitespace()
        .nth(3)
        .context("df line has no 4th column")?;
    let kib: u64 = field
        .parse()
        .with_context(|| format!("df free column {field:?} is not a number"))?;
    if kib == 0 {
        bail!("df reports 0 KiB free; refusing to treat that as a reading");
    }
    Ok(kib)
}

/// Free KiB on the filesystem holding `path`.
pub fn free_kib(path: &Path) -> Result<u64> {
    let out = Command::new("df")
        .args(["-Pk"])
        .arg(path)
        .output()
        .context("failed to run df")?;
    if !out.status.success() {
        bail!("df failed: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    parse_df_free_kib(&String::from_utf8_lossy(&out.stdout))
}

fn is_gate_name(name: &str) -> bool {
    name.strip_prefix("gate-")
        .is_some_and(|h| h.len() == 12 && h.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
}

fn canon(p: &Path) -> PathBuf {
    p.canonicalize().unwrap_or_else(|_| p.to_path_buf())
}

/// Registered worktrees directly under `<main_root>/.worktrees/` named `gate-` plus 12 lowercase hex characters.
pub fn gate_worktrees(main_root: &Path) -> Result<Vec<PathBuf>> {
    let dir = canon(&main_root.join(".worktrees"));
    let listing = git(main_root, &["worktree", "list", "--porcelain"])?;
    Ok(listing
        .lines()
        .filter_map(|l| l.strip_prefix("worktree "))
        .map(PathBuf::from)
        .filter(|p| p.parent() == Some(dir.as_path()))
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(is_gate_name)
        })
        .collect())
}

/// Removes every gate worktree except those in `keep`; returns how many were removed. A failure is printed, not fatal.
pub fn prune_gate_worktrees(main_root: &Path, keep: &[PathBuf]) -> Result<usize> {
    let keep: Vec<PathBuf> = keep.iter().map(|p| canon(p)).collect();
    let mut removed = 0;
    for path in gate_worktrees(main_root)? {
        if keep.contains(&path) {
            continue;
        }
        match git(
            main_root,
            &["worktree", "remove", "--force", &path.to_string_lossy()],
        ) {
            Ok(_) => removed += 1,
            Err(e) => println!("could not remove {}: {e:#}", path.display()),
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

/// Before any worktree exists: if disk is low, prune every gate worktree, then fail if it is still low.
pub fn guard_free_disk(main_root: &Path) -> Result<()> {
    if free_kib(main_root)? >= MIN_FREE_KIB {
        return Ok(());
    }
    prune_gate_worktrees(main_root, &[])?;
    let free = free_kib(main_root)?;
    if free < MIN_FREE_KIB {
        bail!(
            "not enough free disk: {} GiB free, the gate needs at least 10 GiB",
            free / (1024 * 1024)
        );
    }
    Ok(())
}
