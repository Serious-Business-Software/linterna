//! Browser-local save slots: one `localStorage` entry per slot, named by [`save_key`], so a save replaces only its
//! own entry. Storage is small (about 5 MiB a site) and some browsers clear it after a week without a visit.

use crate::settings::Storage;
use game::save::{SaveStore, valid_slot};

/// The browser storage entry that holds `game`'s save in `slot`.
pub fn save_key(game: &str, slot: &str) -> String {
    format!("linterna.save.{game}.{slot}")
}

/// One game's save slots over browser storage. It reads and writes only entries named by [`save_key`] for its
/// game, and lists only valid slot names, so another game whose name starts with this one's is never listed.
#[derive(Clone, Debug, Default)]
pub struct WebSaves<S> {
    storage: S,
    prefix: String,
}

impl<S> WebSaves<S> {
    /// The slots of `game` (its `Game::NAME`) over `storage`.
    pub fn new(storage: S, game: &str) -> Self {
        Self {
            storage,
            prefix: save_key(game, ""),
        }
    }

    /// The storage it reads and writes.
    pub fn storage(&self) -> &S {
        &self.storage
    }

    pub fn storage_mut(&mut self) -> &mut S {
        &mut self.storage
    }
}

impl<S: Storage> SaveStore for WebSaves<S> {
    fn read(&self, slot: &str) -> Result<Option<String>, String> {
        self.storage.get(&format!("{}{slot}", self.prefix))
    }

    fn write(&mut self, slot: &str, text: &str) -> Result<(), String> {
        self.storage.set(&format!("{}{slot}", self.prefix), text)
    }

    fn remove(&mut self, slot: &str) -> Result<bool, String> {
        self.storage.remove(&format!("{}{slot}", self.prefix))
    }

    fn slots(&self) -> Result<Vec<String>, String> {
        let keys = self.storage.keys()?;
        Ok(keys
            .iter()
            .filter_map(|key| key.strip_prefix(self.prefix.as_str()))
            .filter(|slot| valid_slot(slot))
            .map(str::to_owned)
            .collect())
    }
}

/// The save slots the browser player uses for `game`, over the page's `localStorage`.
#[cfg(target_arch = "wasm32")]
pub fn on_page(game: &str) -> WebSaves<crate::settings::LocalStorage> {
    WebSaves::new(crate::settings::LocalStorage, game)
}
