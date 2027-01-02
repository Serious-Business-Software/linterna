//! Deterministic Game Boy runtime for Linterna games: eight-button pad, 60 Hz VBlank pacing,
//! 160x144 four-shade PPU tile/OAM projection, four-channel APU event synth, and portable runner.
#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

pub use {fixed, game};

pub mod apu;
pub mod codec;
pub mod device;
pub mod font;
pub mod pace;
pub mod pad;
pub mod ppu;
pub mod prelude;
pub mod pretend;
mod runner;
pub mod saves;
pub mod store;

pub use apu::ApuState;
pub use device::{Buttons, Device, Sram, keys};
pub use pad::GameboyPad;
pub use ppu::{OamSprite, PaletteKind, PpuState, SCREEN_HEIGHT, SCREEN_WIDTH, Shade, Tile2bpp};
pub use runner::{CartridgeRunner, Runner, StartError, draw_ctx};
pub use saves::{SaveBank, SaveFault};
pub use store::SramStore;
