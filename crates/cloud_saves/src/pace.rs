//! When a running game syncs, and what it tells the player. The times are the host's wall clock in milliseconds,
//! so this stays testable and runs anywhere.

use crate::{CloudBackend, CloudError, SyncReport, sync};
use game::save::{SaveStore, SharedStore};

/// The least time between two syncs after saves.
pub const SYNC_GAP_MS: u64 = 30_000;
/// The longest wait before trying again after the cloud was unavailable.
pub const MAX_BACKOFF_MS: u64 = 600_000;

/// Decides when to sync: at the start, then after a save here at most once every [`SYNC_GAP_MS`], waiting twice as
/// long after each run the cloud was unavailable for (up to [`MAX_BACKOFF_MS`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pacer {
    wait_ms: u64,
    next_ms: Option<u64>,
    dirty: bool,
}

impl Default for Pacer {
    fn default() -> Self {
        Pacer {
            wait_ms: SYNC_GAP_MS,
            next_ms: None,
            dirty: true,
        }
    }
}

impl Pacer {
    /// A save was written here.
    pub fn saved(&mut self) {
        self.dirty = true;
    }

    /// Whether to sync at `now_ms`.
    pub fn due(&self, now_ms: u64) -> bool {
        self.dirty && self.next_ms.is_none_or(|next| now_ms >= next)
    }

    /// A sync finished at `now_ms` with `report`. After `Unavailable` it tries again later; otherwise it waits for
    /// the next save.
    pub fn ran(&mut self, now_ms: u64, report: &SyncReport) {
        if let Some(CloudError::Unavailable(_)) = report.stopped {
            self.wait_ms = (self.wait_ms * 2).clamp(SYNC_GAP_MS, MAX_BACKOFF_MS);
        } else {
            self.wait_ms = SYNC_GAP_MS;
            self.dirty = false;
        }
        self.next_ms = Some(now_ms + self.wait_ms);
    }
}

/// Toast lines for the player about `report`: kept conflicts, damaged copies, failures and a lost sign-in. A sync
/// that moved saves quietly, or found the cloud unavailable (play goes on offline), says nothing.
pub fn report_lines(report: &SyncReport) -> Vec<[String; 2]> {
    let title = || "Cloud saves".to_owned();
    let mut lines = Vec::new();
    if !report.conflicts.is_empty() {
        lines.push([
            title(),
            format!("Kept both versions of {}", report.conflicts.join(", ")),
        ]);
    }
    for (slot, _) in &report.damaged {
        lines.push([
            title(),
            format!("The cloud copy of {slot} is damaged; kept this one"),
        ]);
    }
    for (slot, _) in &report.failed {
        lines.push([title(), format!("Could not sync {slot}")]);
    }
    match &report.stopped {
        Some(CloudError::Unauthorized) => {
            lines.push([title(), "Sign in to the cloud again".into()])
        }
        Some(CloudError::Unavailable(_)) | None => {}
        Some(other) => lines.push([title(), format!("Sync stopped: {other}")]),
    }
    lines
}

/// One game's saves synced as a running game does it: when its [`Pacer`] says so, with toast lines for the player.
pub struct PacedSync<S> {
    game: String,
    store: SharedStore<S>,
    backend: Box<dyn CloudBackend>,
    pacer: Pacer,
}

impl<S: SaveStore> PacedSync<S> {
    pub fn new(game: &str, store: SharedStore<S>, backend: Box<dyn CloudBackend>) -> Self {
        PacedSync {
            game: game.to_owned(),
            store,
            backend,
            pacer: Pacer::default(),
        }
    }

    /// Called at the start, after saves are written here (`wrote`) and now and then; syncs if it is time.
    pub fn poll(&mut self, wrote: bool, now_ms: u64) -> Vec<[String; 2]> {
        if wrote {
            self.pacer.saved();
        }
        if !self.pacer.due(now_ms) {
            return Vec::new();
        }
        let report = sync(&self.game, &self.store, &mut *self.backend, now_ms);
        self.pacer.ran(now_ms, &report);
        report_lines(&report)
    }
}
