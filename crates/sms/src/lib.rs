//! Portable `#![no_std]` Sega Master System runtime for Linterna games: authentic 2-player `0xDC`/`0xDD` control pads
//! plus `0x0066` `NMI` Pause, 60 Hz NTSC VBlank pacing, Mode-4 VDP (`256 x 192`, 32-byte CRAM, 4bpp planar tiles,
//! `32 x 28` Name Table, 64 SAT sprites with `0xD0` guard), and SN76489 4-channel PSG audio synthesis.
#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

pub use {fixed, game, schemars, serde};

pub mod abi;
pub mod device;
pub mod font;
pub mod pace;
pub mod pad;
pub mod prelude;
pub mod pretend;
pub mod projector;
pub mod psg;
mod runner;
pub mod vdp;

pub use abi::{ABI_BYTES, read_abi};
pub use device::Device;
pub use pace::{Pace, VBLANK_HZ};
pub use pad::{
    ConsoleButtons, PORT_DC_IDLE, PORT_DD_IDLE, Pad, SmsPad, SmsPadEdges, decode_ports,
    encode_ports,
};
pub use pretend::Pretend;
pub use projector::Projector;
pub use psg::PsgSynth;
pub use runner::{CartridgeRunner, Runner, StartError};
pub use vdp::{SCREEN_HEIGHT, SCREEN_WIDTH, VdpFrame, render_rgba};
