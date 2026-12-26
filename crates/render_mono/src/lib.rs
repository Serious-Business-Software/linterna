//! Draws a [`DrawList`](game::DrawList) in black and white pixels, without a GPU, a floating-point number or the
//! standard library: the picture of a handheld with a one-bit display, and of the same game on a computer.
//!
//! [`Renderer::draw`] makes one [`Frame`] from one [`Scene`]. It is not state: the same scene always gives the same
//! frame, and nothing it does reaches a hash. What it cannot draw it counts in a [`Report`]. The rules are in
//! `docs/superpowers/specs/2026-12-26-one-bit-handheld-contract.md`.
#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

mod canvas;
mod frame;
mod image;
mod ink;
mod painter;
mod place;
mod plane;
mod png;
mod renderer;
mod report;
mod shape;
mod sprite;
mod text;

pub use canvas::Work;
pub use frame::Frame;
pub use painter::{Painter, draw_ctx};
pub use renderer::{Renderer, Scene};
pub use report::{Kind, Report};
