//! Xcode builds a game with `cargo build --locked`, so a release of a game that was never built makes its `Cargo.lock`
//! before any platform is prepared. A check still changes nothing.

use builders::{Artifact, Builder, Builders, GameInfo, Need, Release, ReleaseArgs, Signing};
use std::path::{Path, PathBuf};

/// A platform that can only be prepared once the game has a lock.
struct Locked;

impl Builder for Locked {
    fn platform(&self) -> &str {
        "locked"
    }
    fn needs(&self, _: &GameInfo, _: &Release) -> Vec<Need> {
        Vec::new()
    }
    fn prepare(&self, game: &GameInfo, _: &Release) -> anyhow::Result<()> {
        anyhow::ensure!(game.root.join("Cargo.lock").is_file(), "no Cargo.lock");
        Ok(())
    }
    fn build(&self, _: &GameInfo, _: &Release, out: &Path) -> anyhow::Result<Vec<Artifact>> {
        std::fs::write(out.join("game.bin"), "game")?;
        Ok(vec![Artifact::new(
            "game.bin",
            "binary",
            Signing::NotNeeded,
        )])
    }
}

fn repo(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("builders-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("src/lib.rs"), "").unwrap();
    std::fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"coin_rush\"\nversion = \"1.2.0\"\nedition = \"2024\"\n\n[workspace]\n",
    )
    .unwrap();
    dir
}

fn args(check: bool) -> ReleaseArgs {
    ReleaseArgs {
        game: "coin_rush".into(),
        platform: Vec::new(),
        bump: None,
        unsigned: false,
        check,
    }
}

#[test]
fn a_game_that_was_never_built_gets_its_lock_first() {
    let root = repo("makes-lock");
    let made = Builders::new().with(Locked).release(&root, &args(false));
    assert!(made.unwrap().is_some());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_check_makes_no_lock() {
    let root = repo("checks-lock");
    let made = Builders::new().with(Locked).release(&root, &args(true));
    assert!(made.unwrap().is_none());
    assert!(!root.join("Cargo.lock").exists());
    let _ = std::fs::remove_dir_all(&root);
}
