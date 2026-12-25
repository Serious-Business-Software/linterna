//! The toast the window and web runners show when an achievement unlocks (Q-8): "Achievement unlocked" and its
//! title in a small panel at the top centre of the screen, for [`SHOW_NS`] each, one at a time in unlock order.
//! Other host messages, such as "Saved", show the same way.
//!
//! Like the debug overlay it is presentation only: it is drawn on a copy of the frame's list, never into the
//! session, so it cannot change a hash, a replay or a capture.

use crate::overlay;
use game::DrawList;
use game::progress::Achievement;
use std::collections::VecDeque;

/// The first draw id of the toast's items: the backing, then its two lines.
pub const DRAW_ID: u32 = 0x7e00_0000;
/// How long each toast shows, in nanoseconds of play.
pub const SHOW_NS: u64 = 3_000_000_000;
/// Pixels from the top of the screen to the toast.
const TOP: i32 = 8;

/// What one toast shows.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Toast {
    Unlocked(&'static Achievement),
    Message([String; 2]),
}

/// Toasts waiting to be shown, the first one showing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Toasts {
    queue: VecDeque<Toast>,
    shown_ns: u64,
}

impl Toasts {
    /// Queues a toast for `achievement`.
    pub fn push(&mut self, achievement: &'static Achievement) {
        self.queue.push_back(Toast::Unlocked(achievement));
    }

    /// Queues a toast with a title and a line, such as "Saved" and the slot.
    pub fn push_message(&mut self, title: impl Into<String>, line: impl Into<String>) {
        self.queue
            .push_back(Toast::Message([title.into(), line.into()]));
    }

    /// Queues a toast for each of `achievements`, in order.
    pub fn push_all(&mut self, achievements: impl IntoIterator<Item = &'static Achievement>) {
        self.queue
            .extend(achievements.into_iter().map(Toast::Unlocked));
    }

    /// Queues a toast for each of the achievements `G` just unlocked, unless it announces them itself
    /// (`Game::ACHIEVEMENT_TOASTS`).
    pub fn push_unlocked<G: game::Game>(
        &mut self,
        achievements: impl IntoIterator<Item = &'static Achievement>,
    ) {
        if G::ACHIEVEMENT_TOASTS {
            self.push_all(achievements);
        }
    }

    /// Passes `ns` of play: the showing toast ends once it has shown for [`SHOW_NS`], and the next one starts.
    pub fn advance(&mut self, ns: u64) {
        if self.queue.is_empty() {
            return;
        }
        self.shown_ns = self.shown_ns.saturating_add(ns);
        if self.shown_ns >= SHOW_NS {
            self.queue.pop_front();
            self.shown_ns = 0;
        }
    }

    /// The achievement showing now, if an achievement's toast is showing.
    pub fn current(&self) -> Option<&'static Achievement> {
        match self.queue.front()? {
            Toast::Unlocked(achievement) => Some(achievement),
            Toast::Message(_) => None,
        }
    }

    /// Whether a toast is showing.
    pub fn is_shown(&self) -> bool {
        !self.queue.is_empty()
    }

    /// The showing toast's lines: "Achievement unlocked" and the title, or a message's title and line.
    pub fn lines(&self) -> Option<[String; 2]> {
        match self.queue.front()? {
            Toast::Unlocked(a) => Some(["Achievement unlocked".to_string(), a.title.to_string()]),
            Toast::Message(lines) => Some(lines.clone()),
        }
    }

    /// Appends the showing toast to `out` in screen space, centred at the top of the landscape screen; nothing if
    /// none is showing.
    pub fn draw(&self, out: &mut DrawList) {
        self.draw_on(out, game::Screen::LANDSCAPE.size);
    }

    /// `draw` on a game screen of `size` (`Game::SCREEN.size`, E5 rule 13): centred at the top of that screen.
    pub fn draw_on(&self, out: &mut DrawList, size: [u16; 2]) {
        if let Some(lines) = self.lines() {
            let left = (i32::from(size[0]) - overlay::panel_width(&lines)) / 2;
            overlay::draw_panel(out, &lines, left, TOP, DRAW_ID);
        }
    }
}
