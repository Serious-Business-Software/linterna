//! Browser-local controls settings: one `localStorage` entry holding the whole document.

use runtime::input::{ControlsSettings, ControlsStore, Diagnostic, StoreError};

/// The single browser storage entry that holds every game's saved controls overrides.
pub const CONTROLS_KEY: &str = "linterna.controls";

/// The part of browser storage this adapter needs, so hosts and tests can supply their own.
pub trait Storage {
    fn get(&self, key: &str) -> Result<Option<String>, String>;
    fn set(&mut self, key: &str, value: &str) -> Result<(), String>;
    /// Removes the entry; `false` if there was none. Storage that cannot remove entries says so.
    fn remove(&mut self, key: &str) -> Result<bool, String> {
        Err(format!("this storage cannot remove {key}"))
    }
    /// Every entry's key, in any order. Storage that cannot list its entries says so.
    fn keys(&self) -> Result<Vec<String>, String> {
        Err("this storage cannot list its entries".to_owned())
    }
}

/// A controls store over browser storage. It replaces [`CONTROLS_KEY`] in one write and never
/// touches any other entry, so unrelated page data survives a save.
#[derive(Clone, Debug, Default)]
pub struct WebSettings<S> {
    storage: S,
}

impl<S> WebSettings<S> {
    pub fn new(storage: S) -> Self {
        Self { storage }
    }

    pub fn storage(&self) -> &S {
        &self.storage
    }

    pub fn storage_mut(&mut self) -> &mut S {
        &mut self.storage
    }
}

impl<S: Storage> ControlsStore for WebSettings<S> {
    fn load(&self) -> Result<(ControlsSettings, Vec<Diagnostic>), StoreError> {
        match self.storage.get(CONTROLS_KEY).map_err(StoreError::Read)? {
            Some(text) => Ok(ControlsSettings::decode(&text)),
            None => Ok((ControlsSettings::default(), Vec::new())),
        }
    }

    fn save(&mut self, settings: &ControlsSettings) -> Result<(), StoreError> {
        self.storage
            .set(CONTROLS_KEY, &settings.encode())
            .map_err(StoreError::Write)
    }
}

#[cfg(target_arch = "wasm32")]
pub use browser::LocalStorage;

#[cfg(target_arch = "wasm32")]
mod browser {
    use super::Storage;

    /// The page's `localStorage`, which is unavailable while storage is blocked or disabled.
    #[derive(Clone, Copy, Debug, Default)]
    pub struct LocalStorage;

    fn storage() -> Result<web_sys::Storage, String> {
        let window = web_sys::window().ok_or("no browser window")?;
        window
            .local_storage()
            .map_err(|error| format!("{error:?}"))?
            .ok_or_else(|| "local storage is unavailable".to_owned())
    }

    impl Storage for LocalStorage {
        fn get(&self, key: &str) -> Result<Option<String>, String> {
            storage()?
                .get_item(key)
                .map_err(|error| format!("{error:?}"))
        }

        fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
            storage()?
                .set_item(key, value)
                .map_err(|error| format!("{error:?}"))
        }

        fn remove(&mut self, key: &str) -> Result<bool, String> {
            let storage = storage()?;
            let had = storage
                .get_item(key)
                .map_err(|error| format!("{error:?}"))?
                .is_some();
            storage
                .remove_item(key)
                .map_err(|error| format!("{error:?}"))?;
            Ok(had)
        }

        fn keys(&self) -> Result<Vec<String>, String> {
            let storage = storage()?;
            let count = storage.length().map_err(|error| format!("{error:?}"))?;
            let mut keys = Vec::new();
            for i in 0..count {
                if let Some(key) = storage.key(i).map_err(|error| format!("{error:?}"))? {
                    keys.push(key);
                }
            }
            Ok(keys)
        }
    }
}

/// The controls store the browser player uses, over the page's `localStorage`.
#[cfg(target_arch = "wasm32")]
pub fn controls_store() -> WebSettings<LocalStorage> {
    WebSettings::new(LocalStorage)
}
