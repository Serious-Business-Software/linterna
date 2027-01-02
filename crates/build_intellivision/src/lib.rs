//! Mattel Intellivision platform builder (`platform() -> "intellivision"`), Wasm-to-CP1610 AOT compiler,
//! Intellicart `.rom` + `.bin`/`.cfg` cartridge packager, and CP1610 + STIC + AY-3-8914 PSG hardware emulator.
#![forbid(unsafe_code)]

pub mod aot;
pub mod cp1610;
pub mod emu;
mod fit;
pub mod rom;
pub mod runtime;
mod settings;
mod stage;

pub use settings::Settings;

use anyhow::{Context, Result, bail};
use builders::{Artifact, Builder, GameInfo, Need, Release, Signing, tools};
use std::fs;
use std::path::Path;

/// Packages any `#![no_std]`, float-free Linterna game as a self-contained Mattel Intellivision `.rom` cartridge
/// alongside raw `.bin` + `.cfg` files.
#[derive(Clone, Debug, Default)]
pub struct Intellivision {
    _private: (),
}

impl Intellivision {
    pub const fn new() -> Self {
        Intellivision { _private: () }
    }
}

impl Builder for Intellivision {
    fn platform(&self) -> &str {
        "intellivision"
    }

    fn needs(&self, game: &GameInfo, _: &Release) -> Vec<Need> {
        let mut needs: Vec<Need> = tools::rust_target(&game.root, fit::TARGET)
            .into_iter()
            .collect();
        match Settings::of(game).and_then(|s| fit::check(game, &s)) {
            Ok(maybe_need) => needs.extend(maybe_need),
            Err(why) => needs.push(Need::new(why.to_string(), "Fix it in Cargo.toml.")),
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
        let wasm_bytes = stage::build_game_wasm(game, &settings)?;
        let rom_image = aot::compile_wasm_to_rom(&wasm_bytes, &settings.title, settings.year)?;

        let stem = format!("{}-{}-{}", game.name(), release.version, release.build);
        let rom_name = format!("{stem}.rom");
        let bin_name = format!("{stem}.bin");
        let cfg_name = format!("{stem}.cfg");

        let icart_bytes = rom_image.encode_icart();
        let (bin_bytes, cfg_text) = rom_image.encode_bin_and_cfg();

        fs::write(out.join(&rom_name), &icart_bytes)
            .with_context(|| format!("writing {}", out.join(&rom_name).display()))?;
        fs::write(out.join(&bin_name), &bin_bytes)
            .with_context(|| format!("writing {}", out.join(&bin_name).display()))?;
        fs::write(out.join(&cfg_name), &cfg_text)
            .with_context(|| format!("writing {}", out.join(&cfg_name).display()))?;

        Ok(vec![
            Artifact::new(rom_name, "rom", Signing::NotNeeded),
            Artifact::new(bin_name, "bin", Signing::NotNeeded),
            Artifact::new(cfg_name, "cfg", Signing::NotNeeded),
        ])
    }
}
