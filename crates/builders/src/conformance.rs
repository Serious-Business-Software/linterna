//! What every [`Builder`] must hold to, so a release can rely on it whatever the platform. A builder crate's own test
//! calls [`check`]; [`check_build`] is for a machine that has the platform's tools.

use crate::registry::check_name;
use crate::{Artifact, Builder, GameInfo};
use anyhow::{Context, Result, bail, ensure};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// Writes a small repository into `dir`: the game `coin_rush` at version 1.0.0, beside empty stand-ins for the
/// engine's `linterna` and `web` crates. It is enough for `prepare`; it does not play.
pub fn sample_game(dir: &Path) -> Result<GameInfo> {
    let put = |file: &str, text: &str| -> Result<()> {
        let path = dir.join(file);
        fs::create_dir_all(path.parent().context("a file has a folder")?)?;
        Ok(fs::write(path, text)?)
    };
    put(
        "Cargo.toml",
        "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"3\"\n",
    )?;
    for name in ["coin_rush", "linterna", "web"] {
        let head = format!("[package]\nname = {name:?}\nversion = \"1.0.0\"\nedition = \"2024\"\n");
        put(&format!("crates/{name}/Cargo.toml"), &head)?;
        put(&format!("crates/{name}/src/lib.rs"), "")?;
    }
    put("crates/coin_rush/src/main.rs", "fn main() {}\n")?;
    GameInfo::load(dir, "coin_rush")
}

/// Checks `builder` against `game`, whose repository it may write to: the name is one, `needs` changes no file and
/// says how to fix each thing, and a second `prepare` changes nothing. It needs none of the platform's tools, except
/// any that `prepare` itself runs.
pub fn check(builder: &dyn Builder, game: &GameInfo) -> Result<()> {
    check_name(builder.platform())?;
    for signed in [true, false] {
        let release = game.release(signed)?;
        let before = files(&game.root)?;
        for need in builder.needs(game, &release) {
            ensure!(
                !need.what.trim().is_empty() && !need.fix.trim().is_empty(),
                "a need must say what is missing and how to fix it: {need:?}"
            );
        }
        same(&before, &files(&game.root)?, "`needs`")?;
        builder.prepare(game, &release)?;
        let once = files(&game.root)?;
        builder.prepare(game, &release)?;
        same(&once, &files(&game.root)?, "a second `prepare`")?;
    }
    Ok(())
}

/// Builds `game` unsigned with `builder` and checks that what it reports is there. Fails, naming it, when the machine
/// lacks something.
pub fn check_build(builder: &dyn Builder, game: &GameInfo) -> Result<Vec<Artifact>> {
    let release = game.release(false)?;
    if let Some(need) = builder.needs(game, &release).first() {
        bail!("{}. {}", need.what, need.fix);
    }
    builder.prepare(game, &release)?;
    let out = game.root.join("dist/conformance").join(builder.platform());
    let _ = fs::remove_dir_all(&out);
    fs::create_dir_all(&out)?;
    let made = builder.build(game, &release, &out)?;
    ensure!(!made.is_empty(), "the build reported nothing");
    for artifact in &made {
        let path = &artifact.path;
        ensure!(
            path.is_relative() && out.join(path).exists(),
            "the build reported {}, which is not in its folder",
            path.display()
        );
    }
    Ok(made)
}

type Files = BTreeMap<String, Vec<u8>>;

/// Every file under `root` with its bytes, except build output and git's own.
fn files(root: &Path) -> Result<Files> {
    let mut found = Files::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder)? {
            let entry = entry?;
            let path = entry.path();
            if entry.file_type()?.is_dir() {
                if entry.file_name() != "target" && entry.file_name() != ".git" {
                    folders.push(path);
                }
            } else {
                let name = path.strip_prefix(root)?.to_string_lossy().into_owned();
                found.insert(name, fs::read(&path)?);
            }
        }
    }
    Ok(found)
}

fn same(before: &Files, after: &Files, what: &str) -> Result<()> {
    let mut names = before.keys().chain(after.keys());
    match names.find(|name| before.get(*name) != after.get(*name)) {
        Some(name) => bail!("{what} changed {name}"),
        None => Ok(()),
    }
}
