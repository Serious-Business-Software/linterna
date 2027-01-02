//! Super NES / Super Famicom (`#![no_std]`, float-free) runtime and S-PPU Mode 1 frame projector.
//!
//! Connects any deterministic [`game::Game`] to Super NES 60 Hz NTSC pacing, 12-button `$4218/$4219` joypads,
//! Mode 1 S-PPU hardware structures (15-bit BGR555 CGRAM, 4bpp BG1 tiles, 2bpp BG3 HUD font tiles, and 544-byte OAM),
//! SPC700 / S-DSP BRR synthesizer commands, and battery-backed SRAM saves.
#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

pub use {fixed, game};

pub mod audio;
mod bg;
pub mod device;
mod font;
mod obj;
pub mod pace;
pub mod pad;
mod png;
pub mod ppu;
pub mod prelude;
pub mod pretend;
mod project;
pub mod render;
mod runner;
mod shape;
pub mod sram;

pub use audio::{SoundTable, SpcCommand, SpcPatch, SpcWave};
pub use device::{Device, Joypad, keys, snes_buttons};
pub use pad::SnesPad;
pub use ppu::{DMA_BLOCK_BYTES, OAM_BYTES, PpuFrame, Projector, SCREEN_HEIGHT, SCREEN_WIDTH};
pub use render::render_rgba;
pub use runner::{Runner, StartError};
pub use sram::{DEFAULT_SRAM_BYTES, Sram, SramStore};
