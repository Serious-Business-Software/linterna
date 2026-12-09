//! Browser-local achievements and high scores (Q-8): one `localStorage` entry per game holding its whole record.

use crate::settings::Storage;
use runtime::progress::{Progress, ProgressStore};

/// The browser storage entry that holds `game`'s progress record.
pub fn progress_key(game: &str) -> String {
    format!("linterna.progress.{game}")
}

/// A progress store over browser storage. It writes only its own entry, and sets an unreadable record aside under
/// the same key with `.unreadable` added.
#[derive(Clone, Debug, Default)]
pub struct WebProgress<S> {
    storage: S,
    key: String,
}

impl<S> WebProgress<S> {
    /// The store for `game` (its `Game::NAME`) over `storage`.
    pub fn new(storage: S, game: &str) -> Self {
        Self {
            storage,
            key: progress_key(game),
        }
    }

    /// The storage it reads and writes.
    pub fn storage(&self) -> &S {
        &self.storage
    }
}

impl<S: Storage> ProgressStore for WebProgress<S> {
    fn load(&self) -> Result<Option<Progress>, String> {
        match self.storage.get(&self.key)? {
            Some(text) if !text.is_empty() => Progress::from_json(&text)
                .map(Some)
                .map_err(|e| format!("{}: {e}", self.key)),
            _ => Ok(None),
        }
    }

    fn save(&mut self, progress: &Progress) -> Result<(), String> {
        self.storage.set(&self.key, &progress.to_json())
    }

    fn set_aside(&mut self) -> Result<(), String> {
        if let Some(text) = self.storage.get(&self.key)? {
            self.storage
                .set(&format!("{}.unreadable", self.key), &text)?;
            self.storage.set(&self.key, "")?;
        }
        Ok(())
    }
}
