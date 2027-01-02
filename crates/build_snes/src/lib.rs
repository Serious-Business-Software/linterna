//! Super NES / Super Famicom (`.sfc` LoROM) platform builder, Wasm-to-65C816 AOT compiler, and hardware verification
//! emulator.
//!
//! Packages a `#![no_std]` Linterna game as a Super NES FastROM LoROM `.sfc` cartridge image:
//! 1. Stages a `#![no_std]` `cdylib` shim wrapping the game in [`snes::Runner`].
//! 2. Compiles the game to WebAssembly (`wasm32-unknown-unknown`).
//! 3. Compiles the WebAssembly functions to 65C816 machine code in 32 KiB LoROM banks (`$80:8000` and up). The game's
//!    memory is in the work RAM of the console from `$7E:2000`. What a function keeps in variables is at fixed places in
//!    the 8 KiB below, which the CPU reaches fastest.
//! 4. Adds the code that starts the console, sends pictures in VBlank, talks to the sound chip and keeps saves in the
//!    battery-backed RAM at `$70:0000`, and the cartridge header with its checksum.
#![forbid(unsafe_code)]

pub mod aot;
mod asm;
mod codegen;
pub mod emulator;
mod facts;
mod fit;
mod frames;
pub mod kernel;
mod layout;
mod live;
mod plan;
mod prune;
mod rom;
mod runtime;
mod settings;
pub mod spc_driver;
mod stacks;
mod stage;
mod wasm_ir;
mod wasm_lower;
mod webs;

pub use aot::{LoRomHeader, WASM_LINEAR_BASE, WASM_MAX_LINEAR_BYTES, compile_wasm_to_snes_rom};
pub use settings::{Region, Settings};

use anyhow::{Context, Result, bail, ensure};
use builders::{Artifact, Builder, GameInfo, Need, Release, Signing, tools};
use fit::WASM_TARGET;
use std::fs;
use std::path::Path;

/// The memory that has to be left for what a game allocates. The pictures alone take half of it.
const LEAST_HEAP: u32 = 32 * 1024;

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
        let (title, memory) = (&settings.title, settings.memory);
        let cartridge = aot::compile(&wasm, title, settings.region, mask_ver, Some(memory))?;
        ensure!(
            cartridge.fixed_bytes + LEAST_HEAP <= memory,
            "{} has {} bytes of data and stack, which leaves too little of its {} KiB of memory for the rest. Make \
             its art and tables smaller, or set snes_memory = 120, which makes the game slower.",
            game.package,
            cartridge.fixed_bytes,
            memory / 1024
        );

        let file_name = format!("{}-{}-{}.sfc", game.name(), release.version, release.build);
        let dest = out.join(&file_name);
        fs::create_dir_all(out)
            .with_context(|| format!("creating output directory {}", out.display()))?;
        fs::write(&dest, &cartridge.rom)
            .with_context(|| format!("writing SNES cartridge {}", dest.display()))?;
        ensure!(
            dest.is_file(),
            "SNES cartridge {} was not written",
            dest.display()
        );

        Ok(vec![Artifact::new(file_name, "sfc", Signing::NotNeeded)])
    }
}
