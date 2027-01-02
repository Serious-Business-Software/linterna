//! Super NES / Super Famicom (`.sfc` LoROM) platform builder, Wasm-to-65C816 AOT compiler, and hardware verification
//! emulator.
//!
//! Packages any `#![no_std]` Linterna game as a standalone, hardware-authentic Super NES FastROM LoROM `.sfc`
//! cartridge image:
//! 1. Stages a `#![no_std]` `cdylib` shim wrapping the game in [`snes::Runner`].
//! 2. Compiles the game to WebAssembly (`wasm32-unknown-unknown`).
//! 3. Ahead-of-time compiles all WebAssembly functions directly into native 16-bit WDC 65C816 machine code across
//!    32 KB FastROM LoROM banks (`$80:8000..$FF:FFFF`), mapping linear memory into 128 KB console WRAM (`$7E/$7F`)
//!    and banked LoROM Cartridge RAM (`$70..$7D`).
//! 4. Links the 65C816 hardware boot routine, Sony SPC700 IPL audio driver & BRR instruments, VBlank NMI General DMA
//!    handler, and 64-byte SNES internal cartridge header (`0x7FB0..0x7FFF`) with exact checksum and complement.
#![forbid(unsafe_code)]

pub mod aot;
mod aot_runtime;
pub mod emulator;
mod fit;
mod settings;
pub mod spc_driver;
mod stage;
pub mod wasm_ir;

pub use aot::{LoRomHeader, WASM_LINEAR_BASE, WASM_MAX_LINEAR_BYTES, compile_wasm_to_snes_rom};
pub use settings::{Region, Settings};

use anyhow::{Context, Result, bail, ensure};
use builders::{Artifact, Builder, GameInfo, Need, Release, Signing, tools};
use fit::WASM_TARGET;
use std::fs;
use std::path::Path;

/// Builds a `#![no_std]` Linterna game as a Super NES / Super Famicom `.sfc` LoROM cartridge.
#[derive(Clone, Debug, Default)]
pub struct Snes {
    _private: (),
}

impl Builder for Snes {
    fn platform(&self) -> &str {
        "snes"
    }

    fn needs(&self, game: &GameInfo, _: &Release) -> Vec<Need> {
        let mut needs: Vec<Need> = tools::rust_target(&game.root, WASM_TARGET)
            .into_iter()
            .collect();
        match Settings::of(game).and_then(|settings| fit::check(game, &settings)) {
            Ok(need) => needs.extend(need),
            Err(why) => needs.push(Need::new(
                why.to_string(),
                "Correct it under [package.metadata.linterna] in Cargo.toml.",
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
        if let Some(need) = tools::rust_target(&game.root, WASM_TARGET) {
            bail!("{}. {}", need.what, need.fix);
        }

        let wasm = stage::compile_game_wasm(game, &settings)?;
        let mask_ver = (release.build & 0xFF) as u8;
        let rom = compile_wasm_to_snes_rom(&wasm, &settings.title, settings.region, mask_ver)?;

        let file_name = format!("{}-{}-{}.sfc", game.name(), release.version, release.build);
        let dest = out.join(&file_name);
        fs::create_dir_all(out)
            .with_context(|| format!("creating output directory {}", out.display()))?;
        fs::write(&dest, &rom)
            .with_context(|| format!("writing SNES cartridge {}", dest.display()))?;
        ensure!(
            dest.is_file(),
            "SNES cartridge {} was not written",
            dest.display()
        );

        Ok(vec![Artifact::new(file_name, "sfc", Signing::NotNeeded)])
    }
}
