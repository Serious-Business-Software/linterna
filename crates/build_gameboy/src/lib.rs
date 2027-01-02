//! The Game Boy (`.gb`) platform builder: AOT-compiles deterministic Linterna Rust games
//! into native Sharp SM83 MBC5 cartridges, with an in-tree DMG hardware emulator for verification.
#![forbid(unsafe_code)]

pub mod emu;
pub mod header;
pub mod settings;
pub mod shim;
pub mod sm83_asm;
mod sm83_math;
mod sm83_memory;
pub mod sm83_ops;
pub mod sm83_runtime;
mod sm83_saves;
mod sm83_screen;
mod sm83_stack;
pub mod wasm_aot;

pub use settings::Settings;

use anyhow::{Context, Result, bail};
use builders::{Artifact, Builder, GameInfo, Need, Release, Signing, tools};
use header::HeaderSpec;
use std::fs;
use std::path::Path;

/// Packages a deterministic Linterna game crate into a bootable `.gb` Game Boy ROM cartridge.
#[derive(Clone, Debug, Default)]
pub struct Gameboy;

impl Builder for Gameboy {
    fn platform(&self) -> &str {
        "gameboy"
    }

    fn needs(&self, game: &GameInfo, _: &Release) -> Vec<Need> {
        let mut needs: Vec<Need> = tools::rust_target(&game.root, shim::WASM_TARGET)
            .into_iter()
            .collect();
        match Settings::of(game) {
            Ok(settings) => match settings::check_fit(game, &settings) {
                Ok(Some(need)) => needs.push(need),
                Ok(None) => {}
                Err(err) => needs.push(Need::new(
                    err.to_string(),
                    "Check Cargo.toml and Cargo.lock.",
                )),
            },
            Err(err) => needs.push(Need::new(
                err.to_string(),
                "Correct it under [package.metadata.linterna] in the game's Cargo.toml.",
            )),
        }
        needs
    }

    fn prepare(&self, game: &GameInfo, _: &Release) -> Result<()> {
        let settings = Settings::of(game)?;
        if let Some(need) = settings::check_fit(game, &settings)? {
            bail!("{}. {}", need.what, need.fix);
        }
        Ok(())
    }

    fn build(&self, game: &GameInfo, release: &Release, out: &Path) -> Result<Vec<Artifact>> {
        let settings = Settings::of(game)?;
        if let Some(need) = settings::check_fit(game, &settings)? {
            bail!("{}. {}", need.what, need.fix);
        }
        let wasm = shim::build_game_wasm(game, &settings)?;
        let header = HeaderSpec {
            title: &settings.title,
            cgb: settings.cgb,
            version: (release.build & 0xFF) as u8,
        };
        let rom = wasm_aot::compile_game_wasm_to_gb(&wasm, &header)?;
        let file_name = format!("{}-{}-{}.gb", game.name(), release.version, release.build);
        let out_path = out.join(&file_name);
        fs::write(&out_path, &rom)
            .with_context(|| format!("writing Game Boy cartridge {}", out_path.display()))?;
        Ok(vec![Artifact::new(file_name, "gb", Signing::NotNeeded)])
    }
}
