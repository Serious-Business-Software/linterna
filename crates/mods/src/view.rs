//! What a game shows its mods for one call, and what the call gives back (rule 18).

use crate::api::ModApi;
use std::sync::Arc;

#[derive(Clone, Debug, Default)]
struct ViewData {
    facts: Vec<i64>,
    /// Per table: its column count and its cells, row by row.
    tables: Vec<(usize, u32, Vec<i64>)>,
    dropped: u32,
}

/// Facts and tables for one call, filled from the game's state. Cheap to clone.
#[derive(Clone, Debug, Default)]
pub struct ModView {
    data: Arc<ViewData>,
}

impl ModView {
    /// Every fact 0 and every table empty.
    pub fn new(api: &ModApi) -> ModView {
        let tables = api
            .tables
            .iter()
            .map(|t| (t.columns.len(), t.max_rows, Vec::new()));
        let data = ViewData {
            facts: vec![0; api.facts.len()],
            tables: tables.collect(),
            dropped: 0,
        };
        ModView {
            data: Arc::new(data),
        }
    }

    /// Sets a fact by its index in the API; an unknown index is ignored.
    pub fn set_fact(&mut self, index: usize, value: i64) {
        if let Some(f) = Arc::make_mut(&mut self.data).facts.get_mut(index) {
            *f = value;
        }
    }

    /// Adds a row, one value per column (missing columns are 0, extra values are ignored). Rows past the table's
    /// `max_rows` are dropped and counted.
    pub fn push_row(&mut self, table: usize, row: &[i64]) {
        let data = Arc::make_mut(&mut self.data);
        let Some((columns, max_rows, cells)) = data.tables.get_mut(table) else {
            return;
        };
        if cells.len() / (*columns).max(1) >= *max_rows as usize {
            data.dropped += 1;
            return;
        }
        cells.extend((0..*columns).map(|c| row.get(c).copied().unwrap_or(0)));
    }

    /// Rows dropped because a table was full.
    pub fn dropped(&self) -> u32 {
        self.data.dropped
    }

    /// A fact's value (0 for an unknown index).
    pub fn fact(&self, index: usize) -> i64 {
        self.data.facts.get(index).copied().unwrap_or(0)
    }

    /// The rows a table holds.
    pub fn rows(&self, table: usize) -> usize {
        self.data
            .tables
            .get(table)
            .map_or(0, |(c, _, cells)| cells.len() / (*c).max(1))
    }

    /// One cell, if the table, row and column exist.
    pub fn cell(&self, table: usize, row: usize, column: usize) -> Option<i64> {
        let (columns, _, cells) = self.data.tables.get(table)?;
        if row >= self.rows(table) || column >= *columns {
            return None;
        }
        cells.get(row * columns + column).copied()
    }
}

/// A command a mod issued, by the index of its command in the API, with its arguments (unused ones 0).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Command {
    pub slot: usize,
    pub kind: usize,
    pub args: [i64; 4],
}

/// What a hook call did, for the game to apply with its own code.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    /// Each returning hook's value by slot.
    pub results: Vec<(usize, i64)>,
    pub commands: Vec<Command>,
    /// Slots that faulted in this call.
    pub faulted: Vec<usize>,
    /// Slots skipped because all mods' fuel for the tick was spent (rule 22).
    pub skipped: Vec<usize>,
}
