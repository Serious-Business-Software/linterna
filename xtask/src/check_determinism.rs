//! `cargo xtask check-determinism <path>...`: scan game crates or Rust files for floats and
//! `HashMap`/`HashSet` usage outside comments and literals.
//!
//! This is a syntactic source scan matching the engine gate's checks. It does not expand macros,
//! follow type aliases, inspect un-scanned dependencies, or detect clocks and threads.

use crate::gate::checks::static_checks::{float_violations, hash_map_violations};
use anyhow::{Context, Result, bail};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

fn is_rust_file(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("rs"))
}

fn collect_dir(root: &Path, dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .with_context(|| format!("reading directory {}", dir.display()))?
        .collect::<std::io::Result<Vec<_>>>()
        .with_context(|| format!("listing directory {}", dir.display()))?;
    entries.sort_by_key(std::fs::DirEntry::file_name);

    for entry in entries {
        let path = entry.path();
        let kind = entry
            .file_type()
            .with_context(|| format!("reading file type of {}", path.display()))?;
        if kind.is_symlink() {
            continue;
        }
        let name = entry.file_name();
        if kind.is_dir() {
            let skip = name == "target" || (dir == root && name == "tests");
            if !skip {
                collect_dir(root, &path, out)?;
            }
        } else if kind.is_file() && is_rust_file(&path) {
            out.push(path);
        }
    }
    Ok(())
}

fn collect_files(paths: &[PathBuf]) -> Result<Vec<PathBuf>> {
    if paths.is_empty() {
        bail!("pass at least one Rust file or crate directory to scan");
    }
    let mut discovered = Vec::new();
    for path in paths {
        let meta =
            std::fs::metadata(path).with_context(|| format!("cannot access {}", path.display()))?;
        if meta.is_dir() {
            collect_dir(path, path, &mut discovered)?;
        } else if meta.is_file() {
            if !is_rust_file(path) {
                bail!("{} is not a Rust source file", path.display());
            }
            discovered.push(path.clone());
        } else {
            bail!("{} is neither a file nor a directory", path.display());
        }
    }

    let mut seen = BTreeSet::new();
    let mut unique = Vec::new();
    for path in discovered {
        let key = std::fs::canonicalize(&path)
            .with_context(|| format!("resolving {}", path.display()))?;
        if seen.insert(key) {
            unique.push(path);
        }
    }
    unique.sort();
    Ok(unique)
}

/// Scans the given Rust files or directories (skipping `target/`, top-level `tests/`, and symlinks)
/// for float tokens/literals and `HashMap`/`HashSet` usage outside comments and string literals.
pub fn scan_paths(paths: &[PathBuf]) -> Result<Vec<String>> {
    let files = collect_files(paths)?;
    let mut findings = Vec::new();
    for file in files {
        let text = std::fs::read_to_string(&file)
            .with_context(|| format!("reading {}", file.display()))?;
        let mut per_file: Vec<(usize, &str)> = float_violations(&text)
            .into_iter()
            .map(|line| (line, "float in deterministic code"))
            .chain(hash_map_violations(&text).into_iter().map(|line| {
                (
                    line,
                    "HashMap or HashSet in deterministic code (use Vec or BTreeMap)",
                )
            }))
            .collect();
        per_file.sort();
        for (line, message) in per_file {
            findings.push(format!("{}:{line}: {message}", file.display()));
        }
    }
    Ok(findings)
}
