//! Runs a deterministic Linterna [`Game`](game::Game) on Atari 2600 hardware (and headless tests):
//! 60 Hz NTSC pacing, joystick and console switches, TIA playfield/player/missile/ball projection,
//! two-channel polynomial audio synthesis, and NTSC 128-color software scanline rendering.
//! Float-free, `#![no_std]`, and `#![forbid(unsafe_code)]`.
#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

pub use {fixed, game};

pub mod device;
pub mod pace;
pub mod pad;
pub mod palette;
pub mod prelude;
pub mod pretend;
pub mod project;
mod runner;
pub mod sound;
pub mod tia;

pub use device::{Controls, Device, Switches, keys};
pub use pad::{Atari2600Pad, console_buttons};
pub use runner::{Runner, StartError};
