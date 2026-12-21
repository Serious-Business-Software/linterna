//! `cargo xtask new <name>`: a new game made from `crates/starter` (F-91).
//!
//! Inside this repository the copy goes to `crates/<name>` and stays a workspace member. With `--path` it goes
//! anywhere else as a standalone crate: its own empty `[workspace]`, plain version and edition, and an absolute
//! path to this checkout's `crates/linterna`.

use anyhow::{Context, bail};
use std::path::{Path, PathBuf};

/// The tests a new game gets: game-agnostic checks only, never the starter's own gameplay tests (WG-8). The
/// template names the starter, and `create` renames it like every other copied file.
const AGNOSTIC_TESTS: &str = include_str!("../assets/new_game_test.rs.tmpl");

/// Copies the starter to `dest` (default `crates/<name>`), renamed to `name`, and returns where it went. Of the
/// starter's tests only [`AGNOSTIC_TESTS`] goes along, as `tests/<name>.rs`.
pub fn create(repo: &Path, name: &str, dest: Option<&Path>) -> anyhow::Result<PathBuf> {
    check_name(name)?;
    let starter = repo.join("crates/starter");
    let inside = dest.is_none();
    let dest = dest.map_or_else(|| repo.join("crates").join(name), Path::to_path_buf);
    if dest.exists() {
        bail!("{} already exists", dest.display());
    }
    let linterna =
        std::fs::canonicalize(repo.join("crates/linterna")).context("finding crates/linterna")?;
    for file in files(&starter)? {
        let rel = file.strip_prefix(&starter)?;
        if rel.starts_with("tests") {
            continue;
        }
        let rel = PathBuf::from(rel.to_string_lossy().replace("starter", name));
        let text = std::fs::read_to_string(&file)
            .with_context(|| format!("reading {}", file.display()))?;
        let mut text = rename(&text, name);
        if rel == Path::new("Cargo.toml") {
            text = manifest(&text, name, inside, &linterna);
        }
        let out = dest.join(&rel);
        std::fs::create_dir_all(out.parent().unwrap())?;
        std::fs::write(&out, text).with_context(|| format!("writing {}", out.display()))?;
    }
    let tests = dest.join("tests").join(format!("{name}.rs"));
    std::fs::create_dir_all(tests.parent().unwrap())?;
    std::fs::write(&tests, rename(AGNOSTIC_TESTS, name))
        .with_context(|| format!("writing {}", tests.display()))?;
    Ok(dest)
}

/// A crate name that is also a Rust identifier: a lowercase letter, then lowercase letters, digits or `_`.
fn check_name(name: &str) -> anyhow::Result<()> {
    let mut chars = name.chars();
    let first_ok = chars.next().is_some_and(|c| c.is_ascii_lowercase());
    if !first_ok || !chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') {
        bail!(
            "{name:?} is not a game name: use a lowercase letter, then lowercase letters, digits or _"
        );
    }
    if ["starter", "linterna", "test", "core", "std"].contains(&name) {
        bail!("{name:?} is taken; pick another name");
    }
    Ok(())
}

/// Every file of the starter except build output, in a stable order.
fn files(dir: &Path) -> anyhow::Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .with_context(|| format!("reading {}", dir.display()))?
        .collect::<Result<_, _>>()?;
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for entry in entries {
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            if entry.file_name() != "target" {
                out.extend(files(&path)?);
            }
        } else {
            out.push(path);
        }
    }
    Ok(out)
}

/// `my_game` for the crate and file names, `MyGame` for the game type.
fn rename(text: &str, name: &str) -> String {
    let camel: String = name
        .split('_')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            chars.next().map_or_else(String::new, |c| {
                c.to_ascii_uppercase().to_string() + chars.as_str()
            })
        })
        .collect();
    text.replace("Starter", &camel).replace("starter", name)
}

fn manifest(text: &str, name: &str, inside: bool, linterna: &Path) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut harness = false;
    for line in text.lines() {
        // The starter merges its tests into one binary through `tests/suite`, which is not copied: the new game
        // keeps cargo's automatic discovery, so `tests/<name>.rs` runs as it stands.
        if line == "[[test]]" {
            harness = true;
            continue;
        }
        if harness && !line.is_empty() && !line.starts_with('[') {
            continue;
        }
        harness = false;
        if line == "autotests = false" {
            continue;
        }
        if line.starts_with("description = ") {
            lines.push(format!(
                "description = \"The {name} game, made with Linterna.\""
            ));
        } else if inside {
            lines.push(line.to_string());
        } else if line == "version.workspace = true" {
            lines.push("version = \"0.1.0\"".into());
        } else if line == "edition.workspace = true" {
            lines.push("edition = \"2024\"".into());
        } else if line == "rust-version.workspace = true"
            || line == "[lints]"
            || line == "workspace = true"
        {
            continue;
        } else if line.starts_with("linterna = { path = ") {
            lines.push(line.replace(
                "\"../linterna\"",
                &format!("{:?}", linterna.display().to_string()),
            ));
        } else {
            lines.push(line.to_string());
        }
    }
    let mut out = lines.join("\n");
    while out.contains("\n\n\n") {
        out = out.replace("\n\n\n", "\n\n");
    }
    if !inside {
        out.push_str("\n\n# A crate of its own, not part of an enclosing workspace.\n[workspace]");
    }
    out + "\n"
}
