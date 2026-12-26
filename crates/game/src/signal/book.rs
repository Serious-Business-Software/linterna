use super::{Signal, SignalKind};
use crate::StateHasher;
use crate::prelude::*;
use serde::{Deserialize, Serialize};

/// The last value of every state signal, by kind and `id`: enough to tell a game that starts or loads now what it
/// has missed. Hosts keep one, and [`Shell`](crate::Shell) keeps one for the game inside it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SignalBook {
    /// Sorted by kind and id, so two books that heard the same things are equal and hash the same.
    entries: Vec<Signal>,
}

impl SignalBook {
    /// Notes a signal. One that is only news ([`SignalKind::once`]) is not kept.
    pub fn note(&mut self, signal: Signal) {
        if !signal.kind.is_state() {
            return;
        }
        match self.find(signal.kind, signal.id) {
            Ok(i) => self.entries[i] = signal,
            Err(i) => self.entries.insert(i, signal),
        }
    }

    /// The last value of `kind` for `id`, if it was ever said.
    pub fn get(&self, kind: SignalKind, id: u32) -> Option<i64> {
        self.find(kind, id).ok().map(|i| self.entries[i].value)
    }

    /// Everything to say to a game that missed it, in order: each status as 0 (starting), so the game trusts
    /// nothing it remembers; then the state; then each status as it is.
    pub fn retell(&self) -> impl Iterator<Item = Signal> + '_ {
        let status = || self.entries.iter().filter(|s| s.kind.is_status());
        let starting = status().map(|s| Signal { value: 0, ..*s });
        let state = self.entries.iter().filter(|s| !s.kind.is_status());
        starting
            .chain(state.copied())
            .chain(status().filter(|s| s.value != 0).copied())
    }

    /// Whether nothing was ever noted.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Adds the book to a state hash. An empty one adds nothing, so games without services hash as they always did.
    pub fn hash_into(&self, h: &mut StateHasher) {
        for signal in &self.entries {
            signal.hash_into(h);
        }
    }

    fn find(&self, kind: SignalKind, id: u32) -> Result<usize, usize> {
        self.entries
            .binary_search_by_key(&(kind, id), |s| (s.kind, s.id))
    }
}
