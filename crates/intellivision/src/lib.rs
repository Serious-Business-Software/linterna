//! Portable `#![no_std]` Mattel Intellivision runtime: projects a Linterna [`game::Game`] onto authentic STIC
//! (AY-3-8900) and AY-3-8914 PSG hardware registers, decodes 16-way Disc / side buttons / 12-key keypad inputs,
//! paces ticks at 60 Hz NTSC, and renders 160x96 16-color RGBA frames in software.
#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

pub use {fixed, game};

pub mod controller;
pub mod device;
pub mod grom;
pub mod pace;
pub mod pad;
pub mod palette;
pub mod prelude;
pub mod pretend;
pub mod projector;
pub mod psg;
pub mod render;
mod runner;
pub mod stic;

pub use controller::{ActionButtons, Controller, ControllerPad, DiscDir, KeypadKey};
pub use device::Device;
pub use pad::IntellivisionPad;
pub use runner::{Runner, StartError};
pub use stic::{HardwareFrameWords, Mob, PsgState, SticFrame, SticMode};
