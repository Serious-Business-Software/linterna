//! The Palm OS 68K builder: turns a 160x160 one-bit Linterna game into a Motorola 68000 `.prc`
//! resource database for classic Palm OS 3.5/4.x (MC68EZ328 DragonBall EZ), plus an honest
//! in-tree 68000 emulator for verification.
#![forbid(unsafe_code)]

pub mod m68k;
pub mod prc;

use anyhow::{Result, bail};
use builders::{Artifact, Builder, GameInfo, Need, Release};
use std::path::Path;

/// Builds a 160x160 one-bit Linterna game as a classic 68K Palm OS `.prc` database.
#[derive(Clone, Debug, Default)]
pub struct PalmOs;

impl Builder for PalmOs {
    fn platform(&self) -> &str {
        "palmos"
    }

    fn needs(&self, _game: &GameInfo, _release: &Release) -> Vec<Need> {
        Vec::new()
    }

    fn prepare(&self, _game: &GameInfo, _release: &Release) -> Result<()> {
        Ok(())
    }

    fn build(&self, game: &GameInfo, _release: &Release, _out: &Path) -> Result<Vec<Artifact>> {
        bail!(
            "Palm OS `.prc` translation for `{}` is not wired yet (planned for Stage 2)",
            game.package
        )
    }
}
