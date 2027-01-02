//! The Atari 2600 platform builder (`cargo xtask release <game> --platform atari2600`),
//! WebAssembly-to-6507 AOT cartridge compiler, and cycle-accurate 6507/RIOT/TIA/3E emulator.
#![forbid(unsafe_code)]

pub mod aot;
pub mod emulator;
mod fit;
mod settings;
mod stage;
mod tools;

pub use settings::Settings;
pub use tools::{TARGET, Tools};

use anyhow::{Context, Result, bail};
use builders::{Artifact, Builder, GameInfo, Need, Release, Signing};
use std::fs;
use std::path::Path;

/// Builds a `#![no_std]` Linterna game into a native MOS 6507 + TIA `.a26` cartridge ROM.
#[derive(Clone, Debug, Default)]
pub struct Atari2600 {
    tools: Tools,
}

impl Atari2600 {
    /// Creates a builder with custom toolchain probes (for tests).
    pub fn with_tools(tools: Tools) -> Atari2600 {
        Atari2600 { tools }
    }
}

impl Builder for Atari2600 {
    fn platform(&self) -> &str {
        "atari2600"
    }

    fn needs(&self, game: &GameInfo, _: &Release) -> Vec<Need> {
        let mut needs = self.tools.needs(&game.root);
        match Settings::of(game).and_then(|s| fit::check(game, &s)) {
            Ok(need) => needs.extend(need),
            Err(why) => needs.push(Need::new(
                why.to_string(),
                "Fix it under [package.metadata.linterna] in Cargo.toml.",
            )),
        }
        needs
    }

    fn prepare(&self, game: &GameInfo, _: &Release) -> Result<()> {
        let settings = Settings::of(game)?;
        if let Some(need) = fit::check(game, &settings)? {
            bail!("{}. {}", need.what, need.fix);
        }
        Ok(())
    }

    fn build(&self, game: &GameInfo, release: &Release, out: &Path) -> Result<Vec<Artifact>> {
        let settings = Settings::of(game)?;
        if let Some(need) = fit::check(game, &settings)? {
            bail!("{}. {}", need.what, need.fix);
        }
        let wasm = stage::compile_game_wasm(game, &settings)?;
        let rom = aot::compile_wasm_to_a26(&wasm)?;
        let filename = format!("{}-{}-{}.a26", game.name(), release.version, release.build);
        let dest = out.join(&filename);
        fs::write(&dest, &rom).with_context(|| format!("writing {}", dest.display()))?;
        Ok(vec![Artifact::new(filename, "a26", Signing::NotNeeded)])
    }
}
