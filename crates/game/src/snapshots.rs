//! The states that a session keeps to go back to: not too many, and not too heavy together.

use crate::Game;
use crate::prelude::*;

/// Snapshots kept at most.
const MOST: usize = 64;

/// What they may weigh together before some are dropped, in bytes.
const HEAVY: u64 = 64 << 20;

struct Snapshot<G: Game> {
    tick: u32,
    state: G::State,
    /// What it holds that the one before it does not, by [`Game::snapshot_bytes`].
    bytes: u64,
    /// Made by an edit, not by a tick, so that no other snapshot leads to it.
    edited: bool,
}

pub(crate) struct Snapshots<G: Game> {
    /// By tick.
    kept: Vec<Snapshot<G>>,
    /// All their bytes.
    sum: u64,
    /// The sum from which on dropping some is worth a try.
    heavy: u64,
}

impl<G: Game> Clone for Snapshots<G> {
    fn clone(&self) -> Self {
        let copy = |s: &Snapshot<G>| Snapshot {
            state: s.state.clone(),
            ..*s
        };
        Snapshots {
            kept: self.kept.iter().map(copy).collect(),
            ..*self
        }
    }
}

impl<G: Game> Snapshots<G> {
    pub fn none() -> Self {
        Snapshots {
            kept: Vec::new(),
            sum: 0,
            heavy: HEAVY,
        }
    }

    pub fn starting(tick: u32, state: G::State) -> Self {
        let mut snapshots = Snapshots::none();
        snapshots.add(tick, state, false);
        snapshots
    }

    fn add(&mut self, tick: u32, state: G::State, edited: bool) {
        let last = self.kept.last();
        let bytes = last.map_or(0, |last| G::snapshot_bytes(&state, &last.state));
        self.sum = self.sum.saturating_add(bytes);
        self.kept.push(Snapshot {
            tick,
            state,
            bytes,
            edited,
        });
    }

    /// Adds one, and drops every other one while there are too many or they are too heavy. Says how often it did: the
    /// time between two doubles with each.
    pub fn push(&mut self, tick: u32, state: G::State, edited: bool) -> u32 {
        self.add(tick, state, edited);
        let mut rounds = 0;
        if self.kept.len() > MOST {
            self.drop_every_other(|_| false);
            rounds += 1;
        }
        while self.sum > self.heavy && self.kept.len() > 2 {
            let before = self.sum;
            self.drop_every_other(|s| s.edited);
            rounds += 1;
            self.heavy = HEAVY;
            if before.saturating_sub(self.sum) < before / 4 {
                // The rest is held by nearly every one of them. Dropping more would only make going back slower.
                self.heavy = HEAVY.max(self.sum.saturating_add(self.sum / 4));
                break;
            }
        }
        rounds
    }

    fn drop_every_other(&mut self, spare: impl Fn(&Snapshot<G>) -> bool) {
        self.sum = 0;
        for (i, s) in core::mem::take(&mut self.kept).into_iter().enumerate() {
            if i % 2 == 0 || spare(&s) {
                self.add(s.tick, s.state, s.edited);
            }
        }
    }

    /// Keeps those of the ticks before `end`.
    pub fn truncate(&mut self, end: u32) {
        self.kept.retain(|s| s.tick < end);
        self.sum = self
            .kept
            .iter()
            .fold(0, |sum, s| sum.saturating_add(s.bytes));
        if self.sum <= HEAVY {
            self.heavy = HEAVY;
        }
    }

    /// The last one at `tick` or before.
    pub fn before(&self, tick: u32) -> Option<(u32, &G::State)> {
        let found = self.kept.iter().rev().find(|s| s.tick <= tick)?;
        Some((found.tick, &found.state))
    }

    pub fn len(&self) -> usize {
        self.kept.len()
    }

    pub fn bytes(&self) -> u64 {
        self.sum
    }
}
