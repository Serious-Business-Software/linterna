#![forbid(unsafe_code)]

pub mod fonts;

pub mod app_store;
pub mod aseprite;
pub mod assets;
pub mod audio;
pub mod bundle;
pub mod clip;
pub mod gate;
pub mod import_map;
pub mod ios;
pub mod ios_xcode;
pub mod new_game;
pub mod web;

pub use gate::assertions::assertion_lines;
pub use gate::checks::protected::protected_violations;
pub use gate::checks::size::changed_source_lines;
pub use gate::report::{Report, Status, Tier};
