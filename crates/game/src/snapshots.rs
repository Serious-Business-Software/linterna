//! The states that a session keeps to go back to, including the test edits it cannot replay.

use crate::Game;
use crate::prelude::*;

/// Automatic snapshots kept at most.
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
    /// Explicit state edits kept alongside the automatic snapshots.
    edited: usize,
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
            edited: 0,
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
        self.edited += usize::from(edited);
        self.kept.push(Snapshot {
            tick,
            state,
            bytes,
            edited,
        });
    }

    /// Adds one and thins automatic snapshots when they exceed their count or the states exceed their byte budget.
    /// Returns the number of rounds of thinning so the next automatic snapshots are spaced farther apart.
    pub fn push(&mut self, tick: u32, state: G::State, edited: bool) -> u32 {
        self.add(tick, state, edited);
        let mut rounds = 0;
        if self.automatic_count() > MOST {
            self.thin_automatic();
            rounds += 1;
        }
        while self.sum > self.heavy && self.can_thin_for_weight() {
            let before = self.sum;
            self.thin_for_weight();
            rounds += 1;
            self.heavy = HEAVY;
            if before.saturating_sub(self.sum) < before / 4 {
                // Additional rounds would buy little, for example when explicit edits account for most of the memory.
                self.heavy = HEAVY.max(self.sum.saturating_add(self.sum / 4));
                break;
            }
        }
        rounds
    }

    fn automatic_count(&self) -> usize {
        self.kept.len() - self.edited
    }

    fn can_thin_for_weight(&self) -> bool {
        if self.kept.first().is_some_and(|s| s.edited) {
            self.automatic_count() > 0
        } else {
            self.kept.len() > 2 && self.automatic_count() > 1
        }
    }

    fn thin_for_weight(&mut self) {
        // Preserve chronological spacing unless every odd slot is occupied by an edit.
        if self.kept.iter().skip(1).step_by(2).any(|s| !s.edited) {
            self.thin(|index| index % 2 == 0);
        } else {
            self.thin_automatic();
        }
    }

    fn thin_automatic(&mut self) {
        // An edited first checkpoint already anchors rewinds.
        let mut keep_next = self.kept.first().is_none_or(|s| !s.edited);
        self.thin(|_| {
            let keep = keep_next;
            keep_next = !keep_next;
            keep
        });
    }

    fn thin(&mut self, mut keep_automatic: impl FnMut(usize) -> bool) {
        (self.sum, self.edited) = (0, 0);
        for (index, s) in core::mem::take(&mut self.kept).into_iter().enumerate() {
            if s.edited || keep_automatic(index) {
                self.add(s.tick, s.state, s.edited);
            }
        }
    }

    /// Keeps those of the ticks before `end`.
    pub fn truncate(&mut self, end: u32) {
        let keep = self.kept.partition_point(|s| s.tick < end);
        if keep < self.kept.len() {
            let saturated = self.sum == u64::MAX;
            for s in self.kept.drain(keep..) {
                self.edited -= usize::from(s.edited);
                self.sum = self.sum.saturating_sub(s.bytes);
            }
            if saturated {
                self.sum = self
                    .kept
                    .iter()
                    .fold(0, |sum, s| sum.saturating_add(s.bytes));
            }
        }
        if self.sum <= HEAVY {
            self.heavy = HEAVY;
        }
    }

    /// The last one at `tick` or before.
    pub fn before(&self, tick: u32) -> Option<(u32, &G::State)> {
        let at = self.kept.partition_point(|s| s.tick <= tick);
        let found = &self.kept[at.checked_sub(1)?];
        Some((found.tick, &found.state))
    }

    pub fn len(&self) -> usize {
        self.kept.len()
    }

    pub fn bytes(&self) -> u64 {
        self.sum
    }
}
