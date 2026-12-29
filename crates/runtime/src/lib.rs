//! The lean game runtime: the windowed loop and its helpers, without the `linterna` tool.
#![forbid(unsafe_code)]

#[cfg(target_os = "android")]
pub use android_native;
pub mod a11y;
pub mod app_store;
#[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
pub mod asset_watch;
pub mod bindings;
pub mod bug_report;
pub mod captions;
pub mod clip;
pub mod clock;
pub mod config;
pub mod console;
pub mod devices;
pub mod drawing;
pub mod frame_cost;
pub mod game_keys;
pub mod game_runner;
pub mod game_saves;
#[cfg(feature = "gamepad")]
pub mod gamepad;
pub mod gfx;
pub mod input;
pub mod input_state;
pub mod keys;
pub mod launch;
pub mod one_bit;
pub mod overlay;
pub mod pacer;
pub mod plans;
pub mod platform;
pub mod power;
pub mod profiler;
pub mod progress;
pub mod rewind;
pub mod runner_ui;
pub mod saves;
pub mod screenshot;
pub mod services;
#[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
pub mod shader_watch;
pub mod speed_test;
mod state_summary;
pub mod stats;
pub mod toast;
#[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
pub mod tool_panel;
#[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
pub mod tool_window;
pub mod trace;
pub mod ui_feed;
pub mod video;
pub mod view;
pub mod window;
