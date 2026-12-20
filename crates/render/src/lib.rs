//! Presentation code: camera and interpolation math, GPU instance packing, generated sprite bitmaps, and the headless GPU context with readback.
#![forbid(unsafe_code)]

pub mod atlas;
pub mod bench;
pub mod capture;
pub mod chain;
pub mod clip;
pub mod compare;
pub mod compose;
pub mod draw_list;
pub mod frame;
pub mod from_sim;
pub mod gpu;
pub mod instance;
mod light;
pub mod material;
pub mod mesh;
pub mod mesh_textured;
pub mod normals;
pub mod pipeline;
pub mod plan;
pub mod pool;
pub mod post;
pub mod present;
pub mod readback;
pub mod scope;
pub mod shader;
pub mod shadow;
pub mod sprites;
pub mod text;

pub use draw_list::interpolated_mesh_points;
