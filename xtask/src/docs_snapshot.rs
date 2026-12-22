//! `cargo xtask docs snapshot`: copies the checked pages of one tag into the website repository.

use crate::docs::{Scratch, workspace_version};
use anyhow::{Context, bail, ensure};
use std::path::Path;
use std::process::Command;

/// The version facts a page may use, written `%%NAME%%`.
pub const FACTS: [&str; 3] = ["ENGINE_VERSION", "RUST_VERSION", "TAG"];

fn git(repo: &Path, args: &[&str]) -> anyhow::Result<String> {
    let out = Command::new("git")
        .current_dir(repo)
        .args(args)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .output()?;
    ensure!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr).trim()
    );
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// The toolchain channel in `rust-toolchain.toml`.
fn rust_version(tree: &Path) -> anyhow::Result<String> {
    let text = std::fs::read_to_string(tree.join("rust-toolchain.toml"))?;
    let line = text
        .lines()
        .find(|l| l.trim_start().starts_with("channel"))
        .context("no channel in rust-toolchain.toml")?;
    Ok(line
        .split('=')
        .nth(1)
        .unwrap_or("")
        .trim()
        .trim_matches('"')
        .to_string())
}

/// Copies `from` to `to`, replacing the `%%FACT%%` markers in every page.
fn copy_pages(from: &Path, to: &Path, facts: &[(&str, &str)]) -> anyhow::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let dest = to.join(e.file_name());
        if e.path().is_dir() {
            copy_pages(&e.path(), &dest, facts)?;
        } else {
            let mut text = std::fs::read_to_string(e.path())?;
            for (name, value) in facts {
                text = text.replace(&format!("%%{name}%%"), value);
            }
            std::fs::write(dest, text)?;
        }
    }
    Ok(())
}

/// A tag like `v0.7.0` as numbers, for ordering.
fn tag_key(tag: &str) -> Vec<u64> {
    tag.trim_start_matches('v')
        .split('.')
        .map(|n| n.parse().unwrap_or(0))
        .collect()
}

/// Adds `tag` to the site's `data/docs_versions.json`, newest first, and points `latest` at the newest.
fn update_versions(site: &Path, tag: &str) -> anyhow::Result<()> {
    let path = site.join("data/docs_versions.json");
    let old: serde_json::Value = match std::fs::read_to_string(&path) {
        Ok(t) => serde_json::from_str(&t)?,
        Err(_) => serde_json::json!({"versions": []}),
    };
    let mut versions: Vec<String> = old["versions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(String::from))
        .collect();
    if !versions.iter().any(|v| v == tag) {
        versions.push(tag.to_string());
    }
    versions.sort_by_key(|v| std::cmp::Reverse(tag_key(v)));
    let list = serde_json::json!({"latest": versions[0], "versions": versions});
    std::fs::create_dir_all(path.parent().unwrap())?;
    std::fs::write(path, serde_json::to_string_pretty(&list)? + "\n")?;
    Ok(())
}

/// Checks the pages in `repo`'s `docs/site` against the code at `tag` with `check(pages, tree)`, then writes them to
/// `<site>/content/en/docs/<tag>/` with the version facts filled in and updates the version list. Refuses uncommitted
/// pages, a tag that is not the workspace version, and a failing check, before touching the site.
pub fn snapshot(
    repo: &Path,
    tag: &str,
    site: &Path,
    check: &dyn Fn(&Path, &Path) -> anyhow::Result<bool>,
) -> anyhow::Result<()> {
    ensure!(
        site.join("hugo.toml").exists(),
        "{} is not the website repository (no hugo.toml)",
        site.display()
    );
    let pages = repo.join("docs/site");
    ensure!(pages.is_dir(), "{} has no docs/site", repo.display());
    if !git(repo, &["status", "--porcelain", "--", "docs/site"])?.is_empty() {
        bail!(
            "docs/site has uncommitted changes; commit them first so the snapshot is reproducible"
        );
    }
    git(
        repo,
        &[
            "rev-parse",
            "--verify",
            &format!("refs/tags/{tag}^{{commit}}"),
        ],
    )
    .map_err(|_| anyhow::anyhow!("no tag {tag} in {}", repo.display()))?;
    let tree = Scratch::at(repo, tag)?;
    let version = workspace_version(&tree.path)?;
    ensure!(
        tag == format!("v{version}"),
        "tag {tag} is not the workspace version {version} at that tag"
    );
    ensure!(
        check(&pages, &tree.path)?,
        "docs check failed against {tag}; nothing was written"
    );
    let rust = rust_version(&tree.path)?;
    let dest = site.join("content/en/docs").join(tag);
    if dest.exists() {
        std::fs::remove_dir_all(&dest)?;
    }
    copy_pages(
        &pages,
        &dest,
        &[
            ("ENGINE_VERSION", &version),
            ("RUST_VERSION", &rust),
            ("TAG", tag),
        ],
    )?;
    update_versions(site, tag)
}

/// `cargo xtask docs snapshot`: the real check, the repository this xtask is in.
pub fn run_snapshot(repo: &Path, tag: &str, site: &Path) -> anyhow::Result<()> {
    snapshot(repo, tag, site, &|pages, tree| {
        crate::docs::check_tree(pages, tree, tag)
    })?;
    println!(
        "wrote docs for {tag} into {}",
        site.join("content/en/docs").join(tag).display()
    );
    Ok(())
}
