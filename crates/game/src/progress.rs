//! Local achievements and high scores (Q-8). A game declares them with [`Game::achievements`](crate::Game::achievements)
//! and [`Game::score_tables`](crate::Game::score_tables), and reports them from `tick` through [`TickCtx`], which
//! emits them as events. They are output, never state: the window and web runners record them in the device's saves
//! (see `runtime::progress`), and headless runs, replays and the agent tools never write anything.

use crate::{Event, TickCtx};

/// The event kind [`TickCtx::unlock`] emits: `id` is the achievement's index in `Game::achievements`.
pub const UNLOCK: &str = "achievement";
/// The event kind [`TickCtx::progress`] emits: `id` is the achievement's index, `value` the progress reached.
pub const PROGRESS: &str = "achievement_progress";
/// The event kind [`TickCtx::add_progress`] emits: `id` is the achievement's index, `value` the amount to add.
pub const ADD_PROGRESS: &str = "achievement_add";
/// The event kind [`TickCtx::submit_score`] emits: `id` is the table's index in `Game::score_tables`, `value` the
/// score.
pub const SCORE: &str = "high_score";

/// One achievement in a game's fixed list. Its `id` is what the save keeps, so it must never change once shipped;
/// the list may be reordered or grown freely.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Achievement {
    /// The saved name: letters, digits, `-` and `_` by convention.
    pub id: &'static str,
    /// The name a player sees.
    pub title: &'static str,
    /// What earns it.
    pub description: &'static str,
    /// Whether a list should show it only once it is unlocked.
    pub hidden: bool,
    /// For an achievement earned over time: the progress that unlocks it, such as 100 for "defeat 100 zombies".
    pub target: Option<u32>,
}

impl Achievement {
    /// A visible achievement unlocked all at once.
    pub const fn new(
        id: &'static str,
        title: &'static str,
        description: &'static str,
    ) -> Achievement {
        Achievement {
            id,
            title,
            description,
            hidden: false,
            target: None,
        }
    }

    /// The same achievement, hidden until unlocked.
    pub const fn hidden(mut self) -> Achievement {
        self.hidden = true;
        self
    }

    /// The same achievement, unlocked when its progress reaches `target`.
    pub const fn target(mut self, target: u32) -> Achievement {
        self.target = Some(target);
        self
    }
}

/// Which scores rank first in a [`ScoreTable`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Better {
    /// Higher scores rank first (points).
    Higher,
    /// Lower scores rank first (times, moves).
    Lower,
}

/// One high-score table: the best `size` scores, best first. A score equal to one already in the table ranks below
/// it, so whoever reached a score first keeps the higher place, and a score that only ties the last place stays out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScoreTable {
    /// The saved name; like an achievement's, it must never change once shipped.
    pub id: &'static str,
    /// The name a player sees.
    pub title: &'static str,
    /// How many entries the table keeps.
    pub size: u16,
    /// Which scores rank first.
    pub better: Better,
}

impl ScoreTable {
    /// A table of the `size` highest scores.
    pub const fn new(id: &'static str, title: &'static str, size: u16) -> ScoreTable {
        ScoreTable {
            id,
            title,
            size,
            better: Better::Higher,
        }
    }

    /// The same table, ranking the lowest scores first.
    pub const fn lower_is_better(mut self) -> ScoreTable {
        self.better = Better::Lower;
        self
    }

    /// Whether `score` ranks above `other` in this table.
    pub fn beats(&self, score: i32, other: i32) -> bool {
        match self.better {
            Better::Higher => score > other,
            Better::Lower => score < other,
        }
    }
}

/// An achievement or score report read back from a tick's events.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Report {
    /// Unlock the achievement at this index.
    Unlock { achievement: u32 },
    /// The achievement at this index has reached `value`.
    Progress { achievement: u32, value: u32 },
    /// Add `amount` to the achievement's progress, for counts kept across runs.
    AddProgress { achievement: u32, amount: u32 },
    /// A finished score for the table at this index.
    Score { table: u32, score: i32 },
}

impl Report {
    /// The report an event carries, if it is one.
    pub fn from_event(event: &Event) -> Option<Report> {
        let count = || u32::try_from(event.value).ok();
        Some(match event.kind {
            UNLOCK => Report::Unlock {
                achievement: event.id,
            },
            PROGRESS => Report::Progress {
                achievement: event.id,
                value: count()?,
            },
            ADD_PROGRESS => Report::AddProgress {
                achievement: event.id,
                amount: count()?,
            },
            SCORE => Report::Score {
                table: event.id,
                score: event.value,
            },
            _ => return None,
        })
    }
}

fn clamp(v: u32) -> i32 {
    i32::try_from(v).unwrap_or(i32::MAX)
}

impl TickCtx {
    /// Unlocks the achievement at `achievement` in `Game::achievements`. Reporting it again is harmless.
    pub fn unlock(&mut self, achievement: u32) {
        self.emit(UNLOCK, achievement, 0);
    }

    /// Reports that the achievement at `achievement` has reached `value`; the save keeps the highest value
    /// reported, and unlocks the achievement when it reaches the target.
    pub fn progress(&mut self, achievement: u32, value: u32) {
        self.emit(PROGRESS, achievement, clamp(value));
    }

    /// Adds `amount` to the achievement's saved progress, for counts kept across runs.
    pub fn add_progress(&mut self, achievement: u32, amount: u32) {
        self.emit(ADD_PROGRESS, achievement, clamp(amount));
    }

    /// Submits a finished score to the table at `table` in `Game::score_tables`.
    pub fn submit_score(&mut self, table: u32, score: i32) {
        self.emit(SCORE, table, score);
    }
}
