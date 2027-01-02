//! Game-agnostic build tooling: sprite atlases (`assets`), Aseprite import (`aseprite`), audio encoding (`audio`),
//! Android & Google Play builds (`android`, `android_gradle`), iOS apps and Xcode projects (`ios`, `ios_xcode`),
//! App Store & Play Store screenshots (`app_store`), browser builds (`web`) and the private-information scan (`scan_private`). Every function takes the repository root or the paths it works on, so the engine's `xtask` and a game
//! repository's `xtask` share it.
#![forbid(unsafe_code)]

pub mod android;
pub mod android_gradle;
pub mod android_services;
pub mod android_social;
pub mod app_store;
pub mod apple_social;
pub mod apple_store;
pub mod aseprite;
pub mod assets;
pub mod audio;
pub mod engine_source;
pub mod frame_rate;
pub mod ios;
pub mod ios_xcode;
pub mod model_stage;
pub mod models3d;
mod models3d_bend;
pub mod models3d_cloth;
mod models3d_cluster_error;
pub mod models3d_cluster_levels;
pub mod models3d_clusters;
pub mod models3d_cook;
pub mod models3d_forsyth;
pub mod models3d_levels;
pub mod models3d_lod;
mod models3d_lod_attrs;
mod models3d_moving_levels;
pub mod models3d_opt;
pub mod models3d_pack;
pub mod models3d_pages;
pub mod models3d_qem;
pub mod models3d_qtangent;
pub mod models3d_sim_opt;
pub mod models3d_tex;
pub mod scan_private;
pub mod skel_assets;
pub mod skel_import;
pub mod social_setup;
pub mod splat_convert;
pub mod splat_facings;
pub mod splat_near;
pub mod splat_pack;
pub mod splat_ply;
pub mod splat_skin;
pub mod storekit;
pub mod tex_encode;
pub mod video_assets;
pub mod web;
