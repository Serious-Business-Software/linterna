//! The web host's launch context pieces (E4): the profile store over browser storage, and the browser's clock.

use crate::settings::Storage;
use runtime::launch::ProfileStore;

/// The browser storage entry that holds `game`'s profile (E4 rule 18).
pub fn profile_key(game: &str) -> String {
    format!("linterna.profile.{game}")
}

/// A profile store over browser storage. An empty value is nothing saved. An unreadable profile is copied to
/// `<key>.unreadable` (then `.unreadable-2` and so on, never replacing an earlier copy) and the key is emptied only
/// once the copy is written, so a full storage quota is a failed set-aside, not a lost save.
#[derive(Clone, Debug, Default)]
pub struct WebProfile<S> {
    storage: S,
    key: String,
}

impl<S> WebProfile<S> {
    /// The store for `game` (its `Game::NAME`) over `storage`.
    pub fn new(storage: S, game: &str) -> Self {
        Self {
            storage,
            key: profile_key(game),
        }
    }

    /// The storage it reads and writes.
    pub fn storage(&self) -> &S {
        &self.storage
    }

    /// The key of the `n`th set-aside copy, counting from 1.
    pub fn aside_key(&self, n: u32) -> String {
        match n {
            1 => format!("{}.unreadable", self.key),
            n => format!("{}.unreadable-{n}", self.key),
        }
    }
}

impl<S: Storage> ProfileStore for WebProfile<S> {
    fn load(&self) -> Result<Option<Result<String, String>>, String> {
        Ok(self
            .storage
            .get(&self.key)?
            .filter(|t| !t.is_empty())
            .map(Ok))
    }

    fn save(&mut self, json: &str) -> Result<(), String> {
        self.storage.set(&self.key, json)
    }

    fn set_aside(&mut self) -> Result<(), String> {
        let Some(text) = self.storage.get(&self.key)?.filter(|t| !t.is_empty()) else {
            return Ok(());
        };
        let mut n = 1;
        let free = loop {
            let key = self.aside_key(n);
            if self.storage.get(&key)?.is_none_or(|t| t.is_empty()) {
                break key;
            }
            n += 1;
        };
        self.storage.set(&free, &text)?;
        self.storage.set(&self.key, "")
    }
}

#[cfg(target_arch = "wasm32")]
pub use browser::BrowserClock;

#[cfg(target_arch = "wasm32")]
mod browser {
    use game::launch::LocalDate;
    use runtime::launch::HostClock;
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen]
    extern "C" {
        type Date;
        #[wasm_bindgen(constructor)]
        fn new() -> Date;
        #[wasm_bindgen(static_method_of = Date)]
        fn now() -> f64;
        #[wasm_bindgen(method, js_name = getTimezoneOffset)]
        fn timezone_offset(this: &Date) -> f64;
        #[wasm_bindgen(js_namespace = Math)]
        fn random() -> f64;
    }

    /// The browser's clock: the local date from `Date` (E4 rule 14), seeds from `Math.random`, and `Date.now()`.
    #[derive(Clone, Copy, Debug, Default)]
    pub struct BrowserClock;

    impl HostClock for BrowserClock {
        fn today(&mut self) -> Option<LocalDate> {
            let secs = (Date::now() / 1000.0).floor() as i64;
            // `getTimezoneOffset` is minutes west of UTC.
            let offset = -(Date::new().timezone_offset() * 60.0) as i32;
            LocalDate::from_unix(secs, offset)
        }

        fn entropy(&mut self) -> u32 {
            (random() * 4_294_967_296.0) as u32
        }

        fn wall_secs(&mut self) -> i64 {
            (Date::now() / 1000.0).floor() as i64
        }
    }
}
