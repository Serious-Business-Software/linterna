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
        self.rect_in(SCREEN_SIZE.map(|v| v as u16))
    }

    /// The safe part of a virtual screen of `size` (`Game::SCREEN.size`) as left, top, right and bottom edges.
    pub fn rect_in(&self, size: [u16; 2]) -> [i32; 4] {
        let [w, h] = size.map(i32::from);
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
    /// A phone or tablet that the player is touching, as the iOS runner starts and App Store screenshots draw:
    /// touch, mobile and touch as the last input, with no safe area.
    pub fn touch_screen() -> Platform {
        Platform {
            touch: true,
            mobile: true,
            last_input: InputKind::Touch,
            safe_area: SafeArea::default(),
        }
    }

    /// Whether prompts should say "Tap" rather than name keys or buttons: the player is touching the screen.
    pub fn prefers_touch_prompts(&self) -> bool {
        self.last_input == InputKind::Touch
    }
}

/// Which way up a game is played on a phone or tablet (M-31). The windowed runner locks the screen to it; desktop
/// windows ignore it. Set with [`Game::ORIENTATION`](crate::Game::ORIENTATION).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Orientation {
    /// Held sideways, either way round (the default).
    #[default]
    Landscape,
    /// Held upright.
    Portrait,
}

/// What touches on the screen do (M-31). Set with [`Game::TOUCH`](crate::Game::TOUCH).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TouchMode {
    /// On-screen controls (a stick, Action and Start) press player one's keys (F-141; the default).
    #[default]
    Controls,
    /// Multi-touch arcade controls with a 4-way floating stick (WASD), primary Action (`J`),
    /// secondary Action (`K`), and top-center Pause (`P`), leaving visual rendering to the game's
    /// own `draw_on` HUD so games can draw custom art instead of generic circles.
    DualControls,
    /// Multi-touch portrait pinball controls: left-half Left Flipper (`J`), right-half Right
    /// Flipper (`K`), bottom-right hold-to-launch Plunger (`Space`), bottom-center Nudge (`W`),
    /// and top-right Pause (`P`). Visuals are drawn by the game via `Game::draw_on`. The zones are fixed positions on a
    /// 720 by 1280 portrait screen, so a game in this mode must use that screen size.
    Pinball,
    /// The first finger down is the pointer, holding the left mouse button, for games played by tapping and
    /// dragging what is under the finger. No controls are drawn.
    Pointer,
    /// As [`TouchMode::Pointer`], and two fingers moving apart or together turn the mouse wheel up or down with the
    /// pointer between them, for maps and boards that zoom. A second finger ends the first one's press, so a game
    /// where a thumb may rest on the screen should use `Pointer`.
    PointerAndPinch,
    /// As [`TouchMode::Pointer`], and every finger, up to five, is in [`Inputs::fingers`](crate::Inputs::fingers), for
    /// games played with two thumbs. The first finger is in both, except while it holds a widget. The others never
    /// press a widget: a game draws its own buttons for them and asks [`Touches`](crate::touches::Touches).
    Fingers,
}

impl TouchMode {
    /// Whether a finger is the mouse pointer in this mode and no controls are drawn or pressed.
    pub const fn is_pointer(self) -> bool {
        matches!(
            self,
            TouchMode::Pointer | TouchMode::PointerAndPinch | TouchMode::Fingers
        )
    }
}

/// The safe part of the world view (M-30): how far from the view's centre, in whole world units, the screen reaches
/// on each side while clear of the device's rounded corners, camera housing and home indicator. Each side is a
/// distance, so all four are positive on a real screen. A game that keeps its HUD in world space, such as a
/// portrait game drawn in world units, places it from these rather than from [`SafeArea`], which measures the
/// letterboxed 16:9 virtual screen. Runners with a window fill it in on every platform (on a desktop it is the whole
/// visible view); it is empty where there is no screen, as in headless captures.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SafeView {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl SafeView {
    /// Nothing is known about the screen.
    pub fn is_empty(&self) -> bool {
        *self == SafeView::default()
    }

    /// The safe width in world units.
    pub fn width(&self) -> i32 {
        self.left + self.right
    }

    /// The safe height in world units.
    pub fn height(&self) -> i32 {
        self.top + self.bottom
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
