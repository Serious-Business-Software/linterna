#![forbid(unsafe_code)]
//! The UI toolkit's host side. The recorded actions, the structural widget tree and `UiState` live in `game`
//! (the simulation checks actions against them); layout, theme, strings, drawing, presentation and input
//! resolution live here, outside the simulation, with no GPU types.

pub use game::{UiAction, UiDir, UiText, WidgetId};

mod env;
mod warning;

pub use env::{Contrast, Insets, TextScale, UiControls, UiEnv};
pub use warning::UiWarning;
