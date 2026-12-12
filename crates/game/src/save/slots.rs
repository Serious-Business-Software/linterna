//! Where save documents live ([`SaveStore`]) and one game's named slots in a store ([`Saves`]).

use super::{SaveError, SaveFile, SaveGame, SaveInfo};
use crate::session::Session;
use std::collections::BTreeMap;
use std::marker::PhantomData;

/// Where a game's save documents are kept, one text document per slot. Slot names reaching a store are already
/// checked by [`valid_slot`] or are engine slots starting with `linterna-`.
pub trait SaveStore {
    /// The slot's document, or `None` if the slot is empty.
    fn read(&self, slot: &str) -> Result<Option<String>, String>;
    /// Replaces the slot's document all at once: after a failure or a crash the slot holds either the old document
    /// or the new one, never a mix.
    fn write(&mut self, slot: &str, text: &str) -> Result<(), String>;
    /// Empties the slot; `false` if it was already empty.
    fn remove(&mut self, slot: &str) -> Result<bool, String>;
    /// Every slot holding a document, in any order.
    fn slots(&self) -> Result<Vec<String>, String>;
}

/// Slots kept in memory, for tests and for hosts with nowhere to keep them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MemoryStore {
    pub docs: BTreeMap<String, String>,
}

impl SaveStore for MemoryStore {
    fn read(&self, slot: &str) -> Result<Option<String>, String> {
        Ok(self.docs.get(slot).cloned())
    }

    fn write(&mut self, slot: &str, text: &str) -> Result<(), String> {
        self.docs.insert(slot.into(), text.into());
        Ok(())
    }

    fn remove(&mut self, slot: &str) -> Result<bool, String> {
        Ok(self.docs.remove(slot).is_some())
    }

    fn slots(&self) -> Result<Vec<String>, String> {
        Ok(self.docs.keys().cloned().collect())
    }
}

/// Whether `slot` is a name a game may save to: 1 to 40 lowercase ASCII letters, digits, `_` or `-` (lowercase
/// because some file systems ignore case), not starting with `linterna-`, which the engine keeps for itself, and not
/// a name Windows reserves for a device.
pub fn valid_slot(slot: &str) -> bool {
    const DEVICES: [&str; 4] = ["con", "prn", "aux", "nul"];
    let device = DEVICES.contains(&slot)
        || ((slot.starts_with("com") || slot.starts_with("lpt"))
            && slot.len() == 4
            && slot.as_bytes()[3].is_ascii_digit());
    (1..=40).contains(&slot.len())
        && slot
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_' || c == b'-')
        && !slot.starts_with("linterna-")
        && !device
}

/// One slot in [`Saves::list`]: its name and its details, or why they cannot be read.
pub type Listed = (String, Result<SaveInfo, SaveError>);

/// One game's save slots in one store: save, load, list and delete by name.
pub struct Saves<G, S> {
    store: S,
    game: PhantomData<fn() -> G>,
}

impl<G: SaveGame, S: SaveStore> Saves<G, S> {
    pub fn new(store: S) -> Self {
        Saves {
            store,
            game: PhantomData,
        }
    }

    /// The store the slots are kept in.
    pub fn store(&self) -> &S {
        &self.store
    }

    pub fn store_mut(&mut self) -> &mut S {
        &mut self.store
    }

    /// Saves `session` at its current tick into `slot`, replacing what was there. `saved_at_ms` is the wall-clock
    /// time in Unix milliseconds, which only the host knows. A failed write leaves the slot's previous save.
    pub fn save(
        &mut self,
        slot: &str,
        session: &Session<G>,
        saved_at_ms: u64,
    ) -> Result<SaveInfo, SaveError> {
        check(slot)?;
        let file = SaveFile::of(session, saved_at_ms)?;
        self.store
            .write(slot, &file.to_json())
            .map_err(SaveError::Store)?;
        Ok(file.info(slot))
    }

    /// Loads `slot` into a session at its saved tick, keeping a snapshot every `snapshot_every` ticks from there.
    pub fn load(&self, slot: &str, snapshot_every: u32) -> Result<Session<G>, SaveError> {
        self.file(slot)?.into_session(snapshot_every)
    }

    /// The details of the save in `slot`, without loading it.
    pub fn info(&self, slot: &str) -> Result<SaveInfo, SaveError> {
        let file = self.file(slot)?;
        if file.game != G::NAME {
            return Err(SaveError::WrongGame {
                expected: G::NAME.into(),
                found: file.game,
            });
        }
        Ok(file.info(slot))
    }

    /// Every slot with a save, sorted by name, each with its details or the reason it cannot be read; a damaged
    /// save is listed, never hidden. Engine slots and names a game could not use are left out.
    pub fn list(&self) -> Result<Vec<Listed>, SaveError> {
        let mut slots = self.store.slots().map_err(SaveError::Store)?;
        slots.retain(|slot| valid_slot(slot));
        slots.sort();
        slots.dedup();
        Ok(slots
            .into_iter()
            .map(|slot| {
                let info = self.info(&slot);
                (slot, info)
            })
            .collect())
    }

    /// Empties `slot`; `false` if it held no save.
    pub fn delete(&mut self, slot: &str) -> Result<bool, SaveError> {
        check(slot)?;
        self.store.remove(slot).map_err(SaveError::Store)
    }

    fn file(&self, slot: &str) -> Result<SaveFile, SaveError> {
        check(slot)?;
        let text = self
            .store
            .read(slot)
            .map_err(SaveError::Store)?
            .ok_or_else(|| SaveError::NotFound(slot.into()))?;
        SaveFile::from_json(&text)
    }
}

fn check(slot: &str) -> Result<(), SaveError> {
    if valid_slot(slot) {
        Ok(())
    } else {
        Err(SaveError::BadSlotName)
    }
}
