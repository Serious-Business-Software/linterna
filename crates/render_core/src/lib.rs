//! The part of drawing that needs no graphics library: cameras and interpolation, the frame a list becomes, text,
//! plan resolution, and images. `render` draws what this crate builds with wgpu and re-exports it at its own paths;
//! a renderer for another system builds on it directly.
#![forbid(unsafe_code)]

pub mod image;
pub mod palette;
