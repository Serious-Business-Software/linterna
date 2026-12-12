//! Game-agnostic build tooling: sprite atlases (`assets`), Aseprite import (`aseprite`) and audio encoding
//! (`audio`). Every function takes the repository root or the paths it works on, so the engine's `xtask` and a game
//! repository's `xtask` share it.
#![forbid(unsafe_code)]

pub mod aseprite;
pub mod assets;
pub mod audio;
