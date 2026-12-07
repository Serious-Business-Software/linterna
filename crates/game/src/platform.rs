//! What a game may know about the device it runs on (F-154). None of it is game state: `Platform` reaches only
//! [`Game::draw_on`](crate::Game::draw_on), so it changes what is drawn (prompts, where the HUD sits) but never a
//! hash. The app going to the background and returning does change state (a game pauses), so it reaches the tick
//! as recorded input bits instead, read with [`Inputs::lifecycle`](crate::Inputs::lifecycle).

use crate::SCREEN_SIZE;

/// The kind of input the player used last.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InputKind {
    #[default]
    KeyboardMouse,
    Touch,
    Controller,
}

/// How far in from each edge of the virtual screen (`SCREEN_SIZE`, 1280 by 720) items are clear of the device's
/// rounded corners, camera housing and home indicator. Zero on desktop and the web.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SafeArea {
    pub top: u16,
    pub bottom: u16,
    pub left: u16,
    pub right: u16,
}

impl SafeArea {
    /// The safe part of the virtual screen as left, top, right and bottom edges.
    pub fn rect(&self) -> [i32; 4] {
        let [w, h] = SCREEN_SIZE;
        [
            i32::from(self.left),
            i32::from(self.top),
            w - i32::from(self.right),
            h - i32::from(self.bottom),
        ]
    }
}

/// The device a game is drawn on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Platform {
    /// The screen takes touches (a phone or tablet).
    pub touch: bool,
    /// A phone or tablet, as opposed to a desktop or laptop.
    pub mobile: bool,
    pub last_input: InputKind,
    pub safe_area: SafeArea,
}

impl Platform {
    /// Whether prompts should say "Tap" rather than name keys or buttons: the player is touching the screen.
    pub fn prefers_touch_prompts(&self) -> bool {
        self.last_input == InputKind::Touch
    }
}

/// The app leaving or returning to the foreground, as seen by the tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lifecycle {
    /// The app is going to the background; this is the last tick before it stops.
    Backgrounded,
    /// The app is back; this is the first tick after it returned.
    Resumed,
}
