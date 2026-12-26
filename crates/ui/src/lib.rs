#![forbid(unsafe_code)]
//! The UI toolkit's host side. The recorded actions, the structural widget tree and `UiState` live in `game`
//! (the simulation checks actions against them); layout, theme, strings, drawing, presentation and input
//! resolution live here, outside the simulation, with no GPU types.

pub use game::{UiAction, UiDir, UiText, WidgetId};

pub mod a11y;
mod cue;
mod draw;
mod env;
mod host;
mod input;
mod layout;
mod prompts;
mod strings;
mod theme;
mod tween;
mod view;
mod warning;

pub use cue::{CueSink, play_cues};
pub use draw::{
    GHOST_LAYER, MODAL_LAYER, SCREEN_LAYER, SCRIM_LAYER, TOOLTIP_LAYER, UI_IDS, draw, text_color,
};
pub use env::{Contrast, Insets, TextScale, UiControls, UiEnv};
pub use host::{Host, draw_capture, draw_capture_in, draw_capture_on, draw_settled};
pub use input::{Resolver, TextEvent, TouchPhase, UiCue, UiPointer, UiTouch, named};
pub use layout::{
    ELLIPSIS, Hit, Layout, Run, RunKind, SCREEN, TextBox, UiRect, describe_ui, headless_prompt,
    layout,
};
pub use prompts::{PromptTable, default_prompt};
pub use strings::Strings;
pub use theme::{
    EDGE_RATIO, SCROLL_BAR, Style, TEXT_RATIO, Theme, ThemeError, ThemeWatch, WidgetState,
    luminance, packed_px, ratio,
};
pub use tween::{APPEAR, DISAPPEAR, Ease, SLIDE, Tween};
pub use view::UiView;
pub use warning::UiWarning;
