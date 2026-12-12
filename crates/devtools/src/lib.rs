//! Game-agnostic build tooling: sprite atlases (`assets`), Aseprite import (`aseprite`), audio encoding (`audio`),
//! iOS apps and Xcode projects (`ios`, `ios_xcode`), App Store screenshots (`app_store`), browser builds (`web`) and the shapes of private information (`scan_private`). Every function takes the repository root or the paths it works on, so the engine's `xtask` and a game
//! repository's `xtask` share it.
#![forbid(unsafe_code)]

pub mod app_store;
pub mod aseprite;
pub mod assets;
pub mod audio;
pub mod ios;
pub mod ios_xcode;
pub mod scan_private;
pub mod web;
