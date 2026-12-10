//! The device's record of a game's achievements and high scores (Q-8), built from the reports a game emits from
//! `tick` (see `game::progress`). Only hosts keep it: it is never game state, so it cannot change a hash or a replay.

use game::Event;
pub use game::progress::ScoreEntry;
use game::progress::{Achievement, Record, Report, ScoreTable};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// One achievement's saved state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AchievementRecord {
    /// Whether it is unlocked.
    #[serde(default)]
    pub unlocked: bool,
    /// The best progress reported, at most the target.
    #[serde(default)]
    pub progress: u32,
}

/// A score that made its table, from [`Progress::record`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NewScore {
    /// The table it entered.
    pub table: &'static ScoreTable,
    /// The score.
    pub score: i32,
    /// The place it took, from 0 for the best.
    pub rank: usize,
}

/// What one call to [`Progress::record`] changed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    /// Achievements unlocked by these events that were not unlocked before, in the order reported.
    pub unlocked: Vec<&'static Achievement>,
    /// Scores that made their table, in the order reported.
    pub scores: Vec<NewScore>,
    /// Whether anything saved changed, so the record needs writing.
    pub changed: bool,
}

/// Every achievement's state and every table's entries, keyed by their ids, as the save keeps them. Ids the game no
/// longer declares are kept untouched.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Progress {
    /// Achievements by id.
    #[serde(default)]
    pub achievements: BTreeMap<String, AchievementRecord>,
    /// Score tables by id, best first.
    #[serde(default)]
    pub scores: BTreeMap<String, Vec<ScoreEntry>>,
    /// The next entry number.
    #[serde(default)]
    pub next_entry: u64,
}

impl Progress {
    /// Records the reports among `events` against the game's `achievements` and `tables`. Reports naming an index
    /// past either list, and every other event, are ignored.
    pub fn record(
        &mut self,
        achievements: &'static [Achievement],
        tables: &'static [ScoreTable],
        events: &[Event],
    ) -> Changes {
        let mut changes = Changes::default();
        for report in events.iter().filter_map(Report::from_event) {
            match report {
                Report::Unlock { achievement } => {
                    self.advance(achievements, achievement, &mut changes, None)
                }
                Report::Progress { achievement, value } => self.advance(
                    achievements,
                    achievement,
                    &mut changes,
                    Some(&|old| old.max(value)),
                ),
                Report::AddProgress {
                    achievement,
                    amount,
                } => self.advance(
                    achievements,
                    achievement,
                    &mut changes,
                    Some(&|old| old.saturating_add(amount)),
                ),
                Report::Score { table, score } => {
                    if let Some(table) = tables.get(table as usize) {
                        self.enter(table, score, &mut changes);
                    }
                }
            }
        }
        changes
    }

    /// Moves an achievement's progress to `next(old)`, at most its target, and unlocks it at the target; with no
    /// `next` (an unlock) it fills the target. Progress for an achievement without a target is ignored.
    fn advance(
        &mut self,
        achievements: &'static [Achievement],
        index: u32,
        changes: &mut Changes,
        next: Option<&dyn Fn(u32) -> u32>,
    ) {
        let Some(achievement) = achievements.get(index as usize) else {
            return;
        };
        let current = self.achievements.get(achievement.id).copied();
        let mut record = current.unwrap_or_default();
        if record.unlocked {
            return;
        }
        match (achievement.target, next) {
            (Some(target), Some(next)) => record.progress = next(record.progress).min(target),
            (Some(target), None) => record.progress = target,
            (None, Some(_)) => return,
            (None, None) => record.unlocked = true,
        }
        record.unlocked |= achievement.target.is_some_and(|t| record.progress >= t);
        if Some(record) == current || (current.is_none() && record == AchievementRecord::default())
        {
            return;
        }
        self.achievements.insert(achievement.id.to_string(), record);
        changes.changed = true;
        if record.unlocked {
            changes.unlocked.push(achievement);
        }
    }

    /// Enters `score` in `table` if it ranks within its size: below every entry it does not beat.
    fn enter(&mut self, table: &'static ScoreTable, score: i32, changes: &mut Changes) {
        let entries = self.scores.entry(table.id.to_string()).or_default();
        let rank = entries
            .iter()
            .position(|e| table.beats(score, e.score))
            .unwrap_or(entries.len());
        if rank >= usize::from(table.size) {
            if entries.is_empty() {
                self.scores.remove(table.id);
            }
            return;
        }
        let entry = self.next_entry;
        entries.insert(rank, ScoreEntry { score, entry });
        entries.truncate(usize::from(table.size));
        self.next_entry += 1;
        changes.scores.push(NewScore { table, score, rank });
        changes.changed = true;
    }

    /// Whether the achievement with this id is unlocked.
    pub fn is_unlocked(&self, id: &str) -> bool {
        self.achievements.get(id).is_some_and(|r| r.unlocked)
    }

    /// The achievement's saved progress, 0 if it has none.
    pub fn progress(&self, id: &str) -> u32 {
        self.achievements.get(id).map_or(0, |r| r.progress)
    }

    /// The table's entries, best first; empty if it has none.
    pub fn scores(&self, id: &str) -> &[ScoreEntry] {
        self.scores.get(id).map_or(&[], Vec::as_slice)
    }

    /// The record as the save writes it.
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// A record from saved JSON, or why it is not one.
    pub fn from_json(text: &str) -> Result<Progress, String> {
        serde_json::from_str(text).map_err(|e| e.to_string())
    }
}

/// What drawing reads (`Game::draw_with`): the same record, read-only.
impl Record for Progress {
    fn is_unlocked(&self, id: &str) -> bool {
        Progress::is_unlocked(self, id)
    }

    fn progress(&self, id: &str) -> u32 {
        Progress::progress(self, id)
    }

    fn scores(&self, table: &str) -> &[ScoreEntry] {
        Progress::scores(self, table)
    }
}

/// The save slot that holds the progress record, beside a game's other slots.
pub const PROGRESS_SLOT: &str = "linterna-progress";

/// Where a host keeps the whole progress record as one document.
pub trait ProgressStore {
    /// The saved record: `None` if nothing is saved yet, an error naming the save if it cannot be read or is not
    /// a record.
    fn load(&self) -> Result<Option<Progress>, String>;
    /// Replaces the saved record.
    fn save(&mut self, progress: &Progress) -> Result<(), String>;
    /// Keeps a save that could not be read out of the way, so the next save does not replace it.
    fn set_aside(&mut self) -> Result<(), String>;
}

/// The desktop and iOS store: the [`PROGRESS_SLOT`] slot, written whole through a temporary file and a rename.
impl ProgressStore for crate::saves::SaveSlots {
    fn load(&self) -> Result<Option<Progress>, String> {
        self.read_json(PROGRESS_SLOT).map_err(|e| format!("{e:#}"))
    }

    fn save(&mut self, progress: &Progress) -> Result<(), String> {
        self.write_json(PROGRESS_SLOT, progress)
            .map_err(|e| format!("{e:#}"))
    }

    fn set_aside(&mut self) -> Result<(), String> {
        crate::saves::SaveSlots::set_aside(self, PROGRESS_SLOT).map_err(|e| format!("{e:#}"))
    }
}

/// In-memory storage, for tests and for hosts without a filesystem.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MemoryProgress {
    /// The saved JSON, if any.
    pub text: Option<String>,
    /// The last text set aside as unreadable.
    pub aside: Option<String>,
    /// How many saves were written.
    pub writes: u32,
}

impl ProgressStore for MemoryProgress {
    fn load(&self) -> Result<Option<Progress>, String> {
        self.text
            .as_deref()
            .map(|text| Progress::from_json(text).map_err(|e| format!("{PROGRESS_SLOT}: {e}")))
            .transpose()
    }

    fn save(&mut self, progress: &Progress) -> Result<(), String> {
        self.text = Some(progress.to_json());
        self.writes += 1;
        Ok(())
    }

    fn set_aside(&mut self) -> Result<(), String> {
        self.aside = self.text.take();
        Ok(())
    }
}

/// A runner's progress: the record loaded from a store, the game's declarations, and the achievements unlocked
/// since the runner last asked, for a toast. A replay's keeper records nothing and never writes.
pub struct ProgressKeeper<S> {
    store: S,
    progress: Progress,
    achievements: &'static [Achievement],
    tables: &'static [ScoreTable],
    recording: bool,
    unlocked: Vec<&'static Achievement>,
}

impl<S: ProgressStore> ProgressKeeper<S> {
    /// Opens the record in `store` for a run of a game with these declarations. A missing save is an empty record.
    /// For live play (`replay` false), an unreadable save is set aside, play starts from an empty record, and the
    /// returned warning says why. For a replay nothing is ever written, not even that.
    pub fn for_run(
        mut store: S,
        achievements: &'static [Achievement],
        tables: &'static [ScoreTable],
        replay: bool,
    ) -> (Self, Option<String>) {
        let (progress, warning) = match store.load() {
            Ok(saved) => (saved.unwrap_or_default(), None),
            Err(why) if replay => (Progress::default(), Some(why)),
            Err(why) => {
                let warning = match store.set_aside() {
                    Ok(()) => format!("{why}; set aside, starting a new record"),
                    Err(e) => format!("{why}; could not set it aside: {e}"),
                };
                (Progress::default(), Some(warning))
            }
        };
        let keeper = ProgressKeeper {
            store,
            progress,
            achievements,
            tables,
            recording: !replay,
            unlocked: Vec::new(),
        };
        (keeper, warning)
    }

    /// Records the reports among one tick's events and writes the record if it changed. A failed write keeps the
    /// change in memory, and the next change writes the whole record again.
    pub fn after_tick(&mut self, events: &[Event]) -> Result<(), String> {
        if !self.recording {
            return Ok(());
        }
        let changes = self.progress.record(self.achievements, self.tables, events);
        self.unlocked.extend(changes.unlocked);
        if changes.changed {
            self.store.save(&self.progress)?;
        }
        Ok(())
    }

    /// The achievements newly unlocked since the last call, in order.
    pub fn take_unlocked(&mut self) -> Vec<&'static Achievement> {
        std::mem::take(&mut self.unlocked)
    }

    /// The record as it stands.
    pub fn progress(&self) -> &Progress {
        &self.progress
    }

    /// The store it writes to.
    pub fn store(&self) -> &S {
        &self.store
    }
}
