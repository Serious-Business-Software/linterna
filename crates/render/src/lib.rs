//! Presentation code: camera and interpolation math, GPU instance packing, generated sprite bitmaps, and the headless GPU context with readback.
#![forbid(unsafe_code)]

pub mod atlas;
pub mod bench;
pub mod capture;
pub mod chain;
pub mod clip;
pub mod compare;
pub mod compose;
#[cfg(feature = "d3")]
pub mod d3;
pub mod from_sim;
pub mod gpu;
pub mod gpu_time;
pub mod granular;
mod light;
pub mod material;
pub mod normals;
pub mod pipeline;
pub mod pool;
pub mod post;
pub mod readback;
pub mod scope;
pub mod shader;
pub mod shadow;
mod video_textures;

/// How much of ground that can be dug this build draws: all of it with the `d3` feature, on every graphics library.
pub const SHAPES_3D: game::d3::Shapes3d = match cfg!(feature = "d3") {
    true => game::d3::Shapes3d::Full,
    false => game::d3::Shapes3d::Missing,
};

pub use render_core::draw_list::interpolated_mesh_points;
pub use render_core::{
    draw_list, frame, instance, mesh, mesh_textured, plan, present, sprites, text, video,
};

#[cfg(feature = "crowd-profile")]
pub mod crowd_profile;
