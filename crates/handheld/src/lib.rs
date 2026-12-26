//! Everything a one-bit handheld needs to run a Linterna game, apart from the handheld: this crate counts the ticks,
//! turns buttons and a crank into recorded inputs, draws, and finds the rows that changed. It has no `unsafe` code and
//! needs no standard library.
//!
//! A device is one implementation of [`Device`], in a crate of its own. The rules are in
//! `docs/superpowers/specs/2026-12-26-one-bit-handheld-contract.md`, with the list of what such a crate has to do.
#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

pub use {fixed, game, render_mono};

pub mod device;
pub mod pace;
pub mod pad;
pub mod prelude;
pub mod pretend;
mod runner;
pub mod sound;
mod store;

pub use device::{Buttons, CrankReading, Device, Files, RowSpans, keys};
pub use runner::{Runner, StartError};
pub use store::FileStore;
