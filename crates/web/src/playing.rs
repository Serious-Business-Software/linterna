//! What the page hears about play, as plain events on `window`: [`LOADED`] once a game is there to start, and then
//! [`Playing::event`] each time play starts or stops. A page for a games site passes them on to that site.

use std::cell::Cell;

/// The module has loaded and has a game to start.
pub const LOADED: &str = "linterna:loaded";

/// Whether the player is playing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Playing {
    Playing,
    /// Play is stopped by the page or the game: a pause, a menu, the end of a run, or a run that is only watched.
    Paused,
    /// Play waits because the page is hidden or the canvas has lost the focus.
    Away,
}

impl Playing {
    /// How things are now: `waits` when time stands still for want of focus ([`crate::runs`]), `stopped` for
    /// everything [`Playing::Paused`] names. A game that is stopped stays so while the player is away.
    pub fn now(waits: bool, stopped: bool) -> Playing {
        match (stopped, waits) {
            (true, _) => Playing::Paused,
            (false, true) => Playing::Away,
            (false, false) => Playing::Playing,
        }
    }

    /// The event the page hears.
    pub fn event(self) -> &'static str {
        match self {
            Playing::Playing => "linterna:playing",
            Playing::Paused => "linterna:paused",
            Playing::Away => "linterna:away",
        }
    }
}

thread_local! {
    static LAST: Cell<Option<Playing>> = const { Cell::new(None) };
}

/// Tells the page how things are now, if it has not just heard so; returns the event it was sent. Nothing is said
/// before play first starts, so a page never hears that a game stopped which had not begun.
pub fn tell(now: Playing) -> Option<&'static str> {
    let last = LAST.with(Cell::get);
    if last == Some(now) || (last.is_none() && now != Playing::Playing) {
        return None;
    }
    LAST.with(|l| l.set(Some(now)));
    say(now.event());
    Some(now.event())
}

/// Sends the event `name` to the page's `window`; nothing outside a browser.
pub(crate) fn say(name: &str) {
    #[cfg(target_arch = "wasm32")]
    if let (Some(window), Ok(event)) = (web_sys::window(), web_sys::Event::new(name)) {
        let _ = window.dispatch_event(&event);
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = name;
}
