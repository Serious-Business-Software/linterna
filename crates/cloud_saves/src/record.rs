//! The sync record: what each slot held when it was last in step with a backend. It lives in the local reserved
//! slot [`RECORD_SLOT`], which is never uploaded and never listed with the game's saves.

use crate::Version;
use game::save::SaveStore;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The local slot that holds the sync record.
pub const RECORD_SLOT: &str = "linterna-cloud";

/// A slot as it was when last in step: the backend's version (if it stored anything) and the content hash (`None`
/// when it was deleted on both sides).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Synced {
    pub version: Option<Version>,
    pub hash: Option<String>,
}

/// Every backend's synced slots, by backend id, so switching accounts starts afresh.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncRecord {
    backends: BTreeMap<String, BTreeMap<String, Synced>>,
}

impl SyncRecord {
    /// The record in `store`. A missing or unreadable record is an empty one: sync then treats every slot that
    /// differs as a conflict, which loses nothing.
    pub fn load(store: &impl SaveStore) -> Result<SyncRecord, String> {
        Ok(store
            .read(RECORD_SLOT)?
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default())
    }

    /// Writes the record to `store` all at once.
    pub fn save(&self, store: &mut impl SaveStore) -> Result<(), String> {
        let text = serde_json::to_string(self).map_err(|e| e.to_string())?;
        store.write(RECORD_SLOT, &text)
    }

    pub fn get(&self, backend: &str, slot: &str) -> Option<&Synced> {
        self.backends.get(backend)?.get(slot)
    }

    pub fn set(&mut self, backend: &str, slot: &str, synced: Synced) {
        let slots = self.backends.entry(backend.to_owned()).or_default();
        slots.insert(slot.to_owned(), synced);
    }

    /// Every slot recorded for `backend`.
    pub fn slots(&self, backend: &str) -> Vec<String> {
        self.backends
            .get(backend)
            .map(|slots| slots.keys().cloned().collect())
            .unwrap_or_default()
    }
}
