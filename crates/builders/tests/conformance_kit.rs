//! The kit every builder's author runs. It must pass a well-behaved builder and catch each promise broken.

use builders::{Artifact, Builder, GameInfo, Need, Release, Signing, conformance};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

#[derive(Clone, Copy, PartialEq)]
enum Fault {
    None,
    Name,
    NeedsWrites,
    EmptyFix,
    PrepareGrows,
    ForgetsFile,
    IgnoresVersion,
}

struct Sample(Fault);

impl Builder for Sample {
    fn platform(&self) -> &str {
        if self.0 == Fault::Name {
            "My Box"
        } else {
            "box"
        }
    }
    fn needs(&self, game: &GameInfo, _: &Release) -> Vec<Need> {
        match self.0 {
            Fault::NeedsWrites => std::fs::write(game.root.join("probe"), "x").unwrap(),
            Fault::EmptyFix => return vec![Need::new("the box kit", "")],
            _ => {}
        }
        Vec::new()
    }
    fn prepare(&self, game: &GameInfo, release: &Release) -> anyhow::Result<()> {
        let path = game.root.join("box.txt");
        let mut text = format!("version {}\n", release.version);
        if self.0 == Fault::PrepareGrows {
            text += &std::fs::read_to_string(&path).unwrap_or_default();
        }
        Ok(std::fs::write(path, text)?)
    }
    fn build(&self, _: &GameInfo, release: &Release, out: &Path) -> anyhow::Result<Vec<Artifact>> {
        let name = match self.0 {
            Fault::IgnoresVersion => "game.box".to_string(),
            _ => format!("game-{}.box", release.version),
        };
        if self.0 != Fault::ForgetsFile {
            std::fs::write(out.join(&name), "game")?;
        }
        Ok(vec![Artifact::new(name, "box", Signing::NotNeeded)])
    }
}

fn game() -> GameInfo {
    static CALLS: AtomicU32 = AtomicU32::new(0);
    let n = CALLS.fetch_add(1, Ordering::SeqCst);
    let dir: PathBuf =
        std::env::temp_dir().join(format!("builders-kit-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    conformance::sample_game(&dir).unwrap()
}

#[test]
fn a_builder_that_keeps_its_promises_passes() {
    let game = game();
    conformance::check(&Sample(Fault::None), &game).unwrap();
    let made = conformance::check_build(&Sample(Fault::None), &game).unwrap();
    assert_eq!(made.len(), 1);
    let _ = std::fs::remove_dir_all(&game.root);
}

#[test]
fn each_broken_promise_is_named() {
    for (fault, says) in [
        (Fault::Name, "platform name"),
        (Fault::NeedsWrites, "`needs` changed probe"),
        (Fault::EmptyFix, "how to fix"),
        (Fault::PrepareGrows, "second `prepare` changed box.txt"),
    ] {
        let game = game();
        let e = conformance::check(&Sample(fault), &game).unwrap_err();
        assert!(e.to_string().contains(says), "{e}");
        let _ = std::fs::remove_dir_all(&game.root);
    }
    let game = game();
    let e = conformance::check_build(&Sample(Fault::ForgetsFile), &game).unwrap_err();
    assert!(e.to_string().contains("game-1.0.0.box"), "{e}");
    let _ = std::fs::remove_dir_all(&game.root);
}

#[test]
fn a_build_that_says_nothing_of_its_version_still_passes_with_its_files() {
    // A version inside a binary cannot be read in general, so the kit does not claim to check it.
    let game = game();
    conformance::check_build(&Sample(Fault::IgnoresVersion), &game).unwrap();
    let _ = std::fs::remove_dir_all(&game.root);
}
