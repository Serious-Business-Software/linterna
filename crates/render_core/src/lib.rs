//! The part of drawing that needs no graphics library: cameras and interpolation, the frame a list becomes, text,
//! plan resolution, and images. `render` draws what this crate builds with wgpu and re-exports it at its own paths;
//! a renderer for another system builds on it directly.
#![forbid(unsafe_code)]

pub mod atlas_page;
#[cfg(feature = "d3")]
pub mod blob3d;
#[cfg(feature = "d3")]
pub mod clusters3d;
#[cfg(feature = "d3")]
pub mod debug_lines3d;
pub mod draw_list;
#[cfg(feature = "d3")]
mod field_previews;
pub mod frame;
#[cfg(feature = "d3")]
pub mod frame3d;
pub mod game_frame;
pub mod image;
pub mod instance;
#[cfg(feature = "d3")]
pub mod lamps3d;
pub mod mesh;
#[cfg(feature = "d3")]
pub mod mesh3d_gen;
pub mod mesh_textured;
mod normal_table;
#[cfg(feature = "d3")]
pub mod pages3d;
pub mod palette;
#[cfg(feature = "d3")]
pub mod particles3d;
pub mod plan;
pub mod present;
pub mod scissor;
pub mod sprites;
pub mod text;
pub mod video;
#[cfg(feature = "d3")]
pub mod view3d;
