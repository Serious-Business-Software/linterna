//! Smooth 3D shapes made from formulas, and ground that can be dug while a game runs.
//!
//! A [`Shape3`] is a small value that answers how far a point is from its surface. A [`FieldDef3`] says how
//! ground is made from one. Everything is in fixed point, so every platform computes the same bits. The design is `docs/superpowers/specs/2026-12-28-sdf-shapes-design.md`.
//!
//! ```
//! use field3d::Shape3;
//! use fixed::{Fx, Vec3Fx};
//!
//! let ball = Shape3::ball(Fx::from_int(2)).at(Vec3Fx::Y);
//! assert_eq!(ball.distance(Vec3Fx::Y), Fx::from_int(-2)); // the centre is two metres inside
//! assert_eq!(ball.distance(Vec3Fx::ZERO), Fx::from_int(-1));
//! ```
#![forbid(unsafe_code)]
// `core` and `alloc` only, so a handheld with no operating system can collide with the same ground.
#![no_std]

extern crate alloc;

mod def;
mod join;
mod raw;
mod shape;
mod solid;

pub use def::{CellSize3, FieldDef3, FieldError3};
pub use shape::Shape3;
