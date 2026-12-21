//! One version and one build number for every platform: both stores' build numbers move together, a release refuses to
//! start while they differ, and a bump touches only the game's own manifest and lock entry.

use builders::{Bump, GameInfo};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// A throwaway repository with one game, `coin_rush`, whose manifest starts with `package`, and an engine crate that
/// shares the workspace's version.
fn repo(package: &str) -> PathBuf {
    static CALLS: AtomicU32 = AtomicU32::new(0);
    let n = CALLS.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("builders-version-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for name in ["coin_rush", "engine"] {
        std::fs::create_dir_all(dir.join("crates").join(name).join("src")).unwrap();
        std::fs::write(dir.join("crates").join(name).join("src/lib.rs"), "").unwrap();
    }
    let put = |file: &str, text: &str| std::fs::write(dir.join(file), text).unwrap();
    put(
        "Cargo.toml",
        "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"3\"\n\n[workspace.package]\nversion = \"0.9.0\"\n",
    );
    put(
        "crates/engine/Cargo.toml",
        "[package]\nname = \"engine\"\nversion.workspace = true\nedition = \"2024\"\n",
    );
    put("crates/coin_rush/Cargo.toml", package);
    put(
        "Cargo.lock",
        "version = 4\n\n[[package]]\nname = \"coin_rush\"\nversion = \"0.0.1\"\n\n[[package]]\nname = \"engine\"\nversion = \"0.9.0\"\n",
    );
    dir
}

fn manifest(root: &Path) -> String {
    std::fs::read_to_string(root.join("crates/coin_rush/Cargo.toml")).unwrap()
}

const OWN: &str = "[package]\n# The version players see.\nname = \"coin_rush\"\nversion = \"1.2.3\"\nedition = \"2024\"\n\n\
    [package.metadata.linterna]\norientation = \"portrait\"\nios_build = 7\n\n[dependencies]\n";

#[test]
fn a_game_is_read_with_its_names_folder_and_settings() {
    let root = repo(OWN);
    let game = GameInfo::load(&root, "coin_rush").unwrap();
    assert_eq!(game.display_name, "Coin Rush");
    assert_eq!(game.name(), "CoinRush");
    assert!(game.dir.ends_with("crates/coin_rush"));
    assert_eq!(game.setting("orientation").unwrap(), "portrait");
    assert!(game.setting("missing").is_none());
    let e = GameInfo::load(&root, "tetris").unwrap_err().to_string();
    assert!(e.contains("tetris"), "{e}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_release_refuses_build_numbers_that_differ_and_a_bump_brings_them_together() {
    let root = repo(OWN);
    let game = GameInfo::load(&root, "coin_rush").unwrap();
    let e = game.release(true).unwrap_err().to_string();
    assert!(e.contains("7") && e.contains("--bump build"), "{e}");

    let release = game.bump(&Bump::Minor, true).unwrap();
    assert_eq!((release.version.as_str(), release.build), ("1.3.0", 8));
    let text = manifest(&root);
    assert_eq!(
        text,
        OWN.replace("1.2.3", "1.3.0")
            .replace("ios_build = 7", "ios_build = 8\nandroid_version_code = 8")
    );
    let again = GameInfo::load(&root, "coin_rush").unwrap();
    assert_eq!(again.release(true).unwrap(), release);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_game_that_shares_its_workspace_version_gets_its_own_and_the_engine_keeps_the_old_one() {
    let root =
        repo("[package]\nname = \"coin_rush\"\nversion.workspace = true\nedition = \"2024\"\n");
    let game = GameInfo::load(&root, "coin_rush").unwrap();
    assert_eq!(game.release(false).unwrap().version, "0.9.0");
    game.bump(&Bump::Major, false).unwrap();
    assert_eq!(
        manifest(&root),
        "[package]\nname = \"coin_rush\"\nversion = \"1.0.0\"\nedition = \"2024\"\n\n\
         [package.metadata.linterna]\nios_build = 2\nandroid_version_code = 2\n"
    );
    let engine = GameInfo::load(&root, "engine").unwrap();
    assert_eq!(engine.release(false).unwrap().version, "0.9.0");
    let lock = std::fs::read_to_string(root.join("Cargo.lock")).unwrap();
    assert!(
        lock.contains("name = \"coin_rush\"\nversion = \"1.0.0\""),
        "{lock}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn planning_a_bump_changes_no_file() {
    let root = repo(OWN);
    let game = GameInfo::load(&root, "coin_rush").unwrap();
    let planned = game.next(&Bump::Patch, true).unwrap();
    assert_eq!((planned.version.as_str(), planned.build), ("1.2.4", 8));
    assert_eq!(manifest(&root), OWN);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_bump_is_a_word_or_a_version_that_is_not_older() {
    let root = repo(OWN);
    let game = GameInfo::load(&root, "coin_rush").unwrap();
    let to = |text: &str| {
        let bump: Bump = text.parse().map_err(|e: anyhow::Error| e.to_string())?;
        let next = game.next(&bump, true).map_err(|e| e.to_string())?;
        Ok::<String, String>(next.version)
    };
    assert_eq!(to("build").unwrap(), "1.2.3");
    assert_eq!(to("patch").unwrap(), "1.2.4");
    assert_eq!(to("minor").unwrap(), "1.3.0");
    assert_eq!(to("major").unwrap(), "2.0.0");
    assert_eq!(to("1.10.0").unwrap(), "1.10.0");
    assert!(to("1.2.2").unwrap_err().contains("older than 1.2.3"));
    for bad in ["1.3", "v1.3.0", "1.3.0-beta", "1.03.0", "1.3.0.1", "next"] {
        assert!(to(bad).is_err(), "{bad:?} was accepted");
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_version_the_stores_refuse_is_an_error() {
    let root = repo(&OWN.replace("1.2.3", "1.2.3-beta.1"));
    let game = GameInfo::load(&root, "coin_rush").unwrap();
    let e = game.release(true).unwrap_err().to_string();
    assert!(e.contains("1.2.3-beta.1"), "{e}");
    let _ = std::fs::remove_dir_all(&root);
}
