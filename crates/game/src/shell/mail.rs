//! What the shell heard from host services for the game inside it, which only ticks while it is played (HS rule 9).

use crate::signal::SignalBook;
use crate::{Signal, StateHasher};
use alloc::collections::VecDeque;
use serde::Serialize;

/// How much news waits through a pause; the oldest goes first.
const NEWS: usize = 8;

#[derive(Clone, Default, Serialize)]
pub(super) struct Mail {
    /// The last value of all state, for a run that starts later.
    book: SignalBook,
    /// What the game hears next, one signal a tick.
    waiting: VecDeque<Signal>,
    /// Whether the game has missed state and must be told all of it when it runs again.
    missed: bool,
}

impl Mail {
    /// The signal for the game's own tick, given the one that arrived with it.
    pub(super) fn deliver(&mut self, arrived: Option<Signal>) -> Option<Signal> {
        if let Some(signal) = arrived {
            self.book.note(signal);
            self.waiting.push_back(signal);
        }
        self.waiting.pop_front()
    }

    /// Keeps a signal that arrived while the game was not running.
    pub(super) fn hold(&mut self, arrived: Option<Signal>) {
        let Some(signal) = arrived else { return };
        if signal.kind.is_state() {
            self.book.note(signal);
            self.missed = true;
            return;
        }
        self.waiting.push_back(signal);
        let news = |s: &Signal| !s.kind.is_state();
        if self.waiting.iter().filter(|s| news(s)).count() > NEWS
            && let Some(oldest) = self.waiting.iter().position(news)
        {
            self.waiting.remove(oldest);
        }
    }

    /// The game's state was replaced by one that has heard nothing.
    pub(super) fn game_replaced(&mut self) {
        self.missed = !self.book.is_empty();
    }

    /// The game runs again: if it missed state it hears all of it, and then the news.
    pub(super) fn resume(&mut self) {
        if core::mem::take(&mut self.missed) {
            let waiting = core::mem::take(&mut self.waiting);
            let news = waiting.into_iter().filter(|s| !s.kind.is_state());
            self.waiting = self.book.retell().chain(news).collect();
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.book.is_empty() && self.waiting.is_empty()
    }

    /// Adds nothing for a game without services, so its hashes stay as they were.
    pub(super) fn hash_into(&self, h: &mut StateHasher) {
        if self.is_empty() {
            return;
        }
        h.write_u32(u32::from(self.missed));
        h.write_u32(self.waiting.len() as u32);
        self.waiting.iter().for_each(|s| s.hash_into(h));
        self.book.hash_into(h);
    }
}
