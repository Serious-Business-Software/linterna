//! What the host knows about the player's device and settings: never part of the simulation.

use crate::PromptTable;
use game::buttons;
use game::platform::InputKind;
use locale::Locale;
use std::collections::BTreeMap;

/// The player's text size setting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextScale {
    #[default]
    P100,
    P125,
    P150,
    P200,
}

impl TextScale {
    pub fn percent(self) -> u32 {
        match self {
            TextScale::P100 => 100,
            TextScale::P125 => 125,
            TextScale::P150 => 150,
            TextScale::P200 => 200,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Contrast {
    #[default]
    Normal,
    High,
}

/// Distances in from each edge of the virtual screen, in whole virtual pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Insets {
    pub top: u16,
    pub right: u16,
    pub bottom: u16,
    pub left: u16,
}

impl From<game::platform::SafeArea> for Insets {
    fn from(safe: game::platform::SafeArea) -> Insets {
        Insets {
            top: safe.top,
            right: safe.right,
            bottom: safe.bottom,
            left: safe.left,
        }
    }
}

/// Which recorded bits drive the UI, from player one. Defaults: confirm ACTION | START, back BACK, tabs unbound (left and
/// right step a focused tab bar either way).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UiControls {
    pub confirm: u16,
    pub back: u16,
    pub next_tab: u16,
    pub prev_tab: u16,
}

impl Default for UiControls {
    fn default() -> UiControls {
        UiControls {
            confirm: buttons::ACTION | buttons::START,
            back: buttons::BACK,
            next_tab: 0,
            prev_tab: 0,
        }
    }
}

/// The host environment a layout and drawing are made for. Later lanes add fields; build one from
/// [`UiEnv::headless`] with struct update syntax.
#[derive(Clone, Debug, PartialEq)]
pub struct UiEnv {
    pub text_scale: TextScale,
    pub contrast: Contrast,
    pub locale: Locale,
    pub reduce_motion: bool,
    pub controls: UiControls,
    /// The device's safe area as insets of the virtual screen, which the host sets from where it places
    /// the screen; zero on desktop.
    pub safe_area: Insets,
    /// The kind of input the player used last, which picks the prompts shown; presentation only.
    pub last_input: InputKind,
    /// The label each prompt shows per kind of input, from the player's bindings.
    pub prompts: PromptTable,
    /// The game's virtual screen (`Game::SCREEN`): its size is what layout places on, and its touch target the least
    /// touch area. The landscape screen by default.
    pub screen: game::Screen,
    /// What the host's services say for the texts the widgets ask for ([`game::widget::TextRef::Service`]), by key
    /// and id; `None` where there are no services, which shows the test texts.
    pub service_text: Option<BTreeMap<(&'static str, u32), String>>,
}

impl UiEnv {
    /// 100% text, normal contrast, English, motion on, default controls, no safe-area insets, keyboard and mouse,
    /// the default prompt labels, and the landscape screen.
    pub fn headless() -> UiEnv {
        UiEnv {
            text_scale: TextScale::P100,
            contrast: Contrast::Normal,
            locale: Locale::parse("en").expect("en is a valid tag"),
            reduce_motion: false,
            controls: UiControls::default(),
            safe_area: Insets::default(),
            last_input: InputKind::KeyboardMouse,
            prompts: PromptTable::new(),
            screen: game::Screen::LANDSCAPE,
            service_text: None,
        }
    }
}
