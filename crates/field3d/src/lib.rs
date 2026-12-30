//! Smooth 3D shapes made from formulas, and ground that can be dug while a game runs.
//!
//! A [`Shape3`] is a small value that answers how far a point is from its surface. A [`Field3`] is ground made from one,
//! kept as distances near its surface. Everything is in fixed point, so every platform computes the same bits. The design is `docs/superpowers/specs/2026-12-28-sdf-shapes-design.md`.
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

mod blob;
mod changes;
mod chunk;
mod def;
mod edit;
mod field;
mod inside;
mod join;
mod mesh;
mod near;
mod pack;
mod preview;
mod raw;
mod ray;
mod save;
mod shape;
mod solid;
mod surface;

pub use blob::{Blob3, BlobFull3, BlobPart3};
pub use def::{CellSize3, FieldDef3, FieldError3};
pub use edit::{Edited3, FieldEdit3};
pub use field::Field3;
pub use mesh::{Edges3, ShapeError3, ShapeMesh3};
pub use near::FieldTri3;
pub use preview::FieldPreview3;
pub use shape::Shape3;
pub use surface::Surface3;
