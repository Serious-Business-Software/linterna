//! Where the game's screen is in the window, and what a change of the window asks of its host (resize and fold
//! contract). Plain code: the phone and desktop runner and the browser player tell it the window once a frame and do
//! what the answer says.

use crate::input::ScreenTurn;
use game::platform::{Orientation, SafeArea};
use game::{ScreenSetup, WindowView};

/// What a host does after [`WindowPlace::update`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowChange {
    /// Nothing.
    None,
    /// The frame is where it was, but the insets or the fold changed: place the screen, and draw the state again
    /// without a tick.
    Redraw,
    /// A pixel means another spot of the game's screen: as [`WindowChange::Redraw`], and let go of every finger and
    /// drop turning that no tick has had.
    Moved,
}

/// Whether an iPad should be asked not to turn its screen: for a game that is played by tilting, once the screen is
/// the way up the game is played. An iPad does not follow `Game::ORIENTATION`, and held too early it would stay the
/// wrong way up.
pub fn holds_turn(tilts: bool, played: Orientation, turn: Option<ScreenTurn>) -> bool {
    let upright = matches!(turn, Some(ScreenTurn::None | ScreenTurn::Half));
    tilts && turn.is_some() && upright == (played == Orientation::Portrait)
}

/// The window as its host last placed the game's screen in it.
#[derive(Clone, Debug, Default)]
pub struct WindowPlace {
    now: Option<Placed>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Placed {
    setup: ScreenSetup,
    size: [u32; 2],
    view: WindowView,
}

impl WindowPlace {
    /// The window now: how the screen is placed in it, its size in pixels and the system's fold strip, as
    /// [`ScreenSetup::window`] takes it. A window with a zero side has no place for anything, so it changes nothing.
    pub fn update(
        &mut self,
        setup: ScreenSetup,
        size: [u32; 2],
        fold: Option<([i32; 4], bool)>,
    ) -> WindowChange {
        if size.contains(&0) {
            return WindowChange::None;
        }
        let view = setup.window(size, fold);
        let next = Placed { setup, size, view };
        let Some(old) = self.now.replace(next) else {
            return WindowChange::Moved;
        };
        if old == next {
            return WindowChange::None;
        }
        let rect = |placed: &Placed| placed.setup.place(placed.size).rect;
        match old.size == size && rect(&old) == rect(&next) {
            true => WindowChange::Redraw,
            false => WindowChange::Moved,
        }
    }

    /// The host has a new surface, whose composer knows nothing: the next update is a change, whatever the window is.
    pub fn forget(&mut self) {
        self.now = None;
    }

    /// The last size with an area, for everything that turns pixels into places.
    pub fn size(&self) -> Option<[u32; 2]> {
        self.now.map(|placed| placed.size)
    }

    /// The window as the game sees it, once there is one.
    pub fn view(&self) -> Option<WindowView> {
        self.now.map(|placed| placed.view)
    }

    /// The covered edges of the game's screen.
    pub fn safe_area(&self) -> SafeArea {
        self.now.map_or_else(SafeArea::default, |placed| {
            placed.setup.place(placed.size).safe
        })
    }
}
