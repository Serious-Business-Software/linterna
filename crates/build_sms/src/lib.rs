//! The Sega Master System (`.sms`) platform builder: stages a Linterna game to WebAssembly, AOT-compiles every Wasm
//! function into native Zilog Z80 machine code across 16 KiB Sega Mapper ROM banks, links the Mode-4 VDP + SN76489 PSG
//! hardware kernel and `"TMR SEGA"` BIOS header, and includes an in-tree hardware verification emulator.
#![forbid(unsafe_code)]

pub mod aot;
pub mod asm;
pub mod emu;
pub mod kernel;
mod kernel_ops;
pub mod rom;
mod settings;
pub mod stage;
mod tools;

pub use settings::Settings;
pub use tools::{Tools, WASM_TARGET};

use anyhow::{Context, Result};
use builders::{Artifact, Builder, GameInfo, Need, Release, Signing};
use std::fs;
use std::path::Path;

/// Builds a Linterna game as a bootable Sega Master System `.sms` cartridge ROM.
#[derive(Clone, Debug, Default)]
pub struct Sms {
    tools: Tools,
}

impl Sms {
    /// Creates a Sega Master System builder using custom `tools` (primarily for deterministic testing).
    pub fn with_tools(tools: Tools) -> Sms {
        Sms { tools }
    }
}

impl Builder for Sms {
    fn platform(&self) -> &str {
        "sms"
    }

    fn needs(&self, game: &GameInfo, _: &Release) -> Vec<Need> {
        let mut needs = self.tools.needs(&game.root);
        if let Err(why) = Settings::of(game) {
            needs.push(Need::new(why.to_string(), "Fix it in Cargo.toml."));
        }
        needs
    }

    fn prepare(&self, game: &GameInfo, _: &Release) -> Result<()> {
        Settings::of(game).map(|_| ())
    }

    fn build(&self, game: &GameInfo, release: &Release, out: &Path) -> Result<Vec<Artifact>> {
        let settings = Settings::of(game)?;
        let wasm = stage::build_staged_wasm(game, &settings)?;
        let product_code = (fnv1a_16(&game.package) % 99_999).max(1) as u16;
        let rom_version = (release.build.min(15)) as u8;
        let rom = aot::compile_game_wasm_to_sms_rom(
            &wasm,
            settings.region,
            product_code,
            rom_version,
            1,
        )?;
        // Verify our own output passes the `"TMR SEGA"` BIOS header & checksum gate before writing.
        rom::verify_tmr_sega_header(&rom)?;

        let file_name = format!("{}-{}-{}.sms", game.name(), release.version, release.build);
        let out_path = out.join(&file_name);
        fs::write(&out_path, &rom).with_context(|| format!("writing {}", out_path.display()))?;
        Ok(vec![Artifact::new(file_name, "sms", Signing::NotNeeded)])
    }
}

fn fnv1a_16(text: &str) -> u32 {
    let mut h: u32 = 0x811C_9DC5;
    for &b in text.as_bytes() {
        h ^= u32::from(b);
        h = h.wrapping_mul(0x0100_0193);
    }
    (h >> 16) ^ (h & 0xFFFF)
}
