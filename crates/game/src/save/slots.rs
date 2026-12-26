//! Where save documents live ([`SaveStore`]) and one game's named slots in a store ([`Saves`]).

use super::{SaveError, SaveFile, SaveGame, SaveInfo};
use crate::launch::SavedSlot;
use crate::prelude::*;
use crate::session::Session;
use alloc::collections::BTreeMap;
use core::marker::PhantomData;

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

/// What every conflict copy's name starts with.
pub const CONFLICT_PREFIX: &str = "linterna-conflict-";

/// The name of the conflict copy of a save of `slot` made at `saved_at_ms` with content hash `hash`, which cloud
/// sync keeps when another save replaces it. The same save always gets the same name.
pub fn conflict_name(slot: &str, saved_at_ms: u64, hash: &str) -> String {
    let short = hash.get(..8).unwrap_or(hash);
    format!("{CONFLICT_PREFIX}{slot}-{saved_at_ms}-{short}")
}

/// The slot, save time and short hash in a conflict copy's name, if it is one.
pub fn parse_conflict_name(name: &str) -> Option<(String, u64, String)> {
    let mut parts = name.strip_prefix(CONFLICT_PREFIX)?.rsplitn(3, '-');
    let short = parts.next()?.to_owned();
    let saved_at_ms = parts.next()?.parse().ok()?;
    let slot = parts.next().filter(|slot| valid_slot(slot))?.to_owned();
    Some((slot, saved_at_ms, short))
}

/// A save kept aside when cloud sync replaced it with a later one from another device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConflictCopy {
    /// The copy's own name, for [`Saves::restore_conflict`] and [`Saves::delete_conflict`].
    pub name: String,
    /// The slot it was replaced in.
    pub slot: String,
    /// Its details, or why they cannot be read.
    pub info: Result<SaveInfo, SaveError>,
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

    /// Loads `slot`, resolving the save's own content manifest in `library` (mods and runtime content, rule 16), so
    /// installing an unrelated pack never breaks an old save.
    pub fn load_in(
        &self,
        slot: &str,
        library: &content::ContentLibrary,
        snapshot_every: u32,
    ) -> Result<Session<G>, SaveError> {
        self.file(slot)?.into_session_in(library, snapshot_every)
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

    /// The slots of `SaveGame::SLOTS` holding a save this game can load, in that order, for a host's
    /// `LaunchContext::saves`. A save that is damaged, another game's or from a newer state version is left out, as
    /// loading it would be refused; only a store that cannot be read is an error.
    pub fn filled(&self) -> Result<Vec<SavedSlot>, SaveError> {
        let mut out = Vec::new();
        for (index, slot) in G::SLOTS.iter().enumerate() {
            let info = match self.info(slot) {
                Ok(info) => info,
                Err(SaveError::Store(why)) => return Err(SaveError::Store(why)),
                Err(_) => continue,
            };
            if info.state_version > G::STATE_VERSION {
                continue;
            }
            out.push(SavedSlot {
                slot: u32::try_from(index).unwrap_or(u32::MAX),
                tick: info.tick,
                saved_at_ms: info.saved_at_ms,
                label: info.label,
            });
        }
        Ok(out)
    }

    /// Empties `slot`; `false` if it held no save.
    pub fn delete(&mut self, slot: &str) -> Result<bool, SaveError> {
        check(slot)?;
        self.store.remove(slot).map_err(SaveError::Store)
    }

    /// Every conflict copy, by slot and then oldest first.
    pub fn conflicts(&self) -> Result<Vec<ConflictCopy>, SaveError> {
        let mut copies: Vec<(String, u64, String)> = (self.store.slots())
            .map_err(SaveError::Store)?
            .into_iter()
            .filter_map(|name| parse_conflict_name(&name).map(|(slot, ms, _)| (slot, ms, name)))
            .collect();
        copies.sort();
        copies.dedup();
        Ok(copies
            .into_iter()
            .map(|(slot, _, name)| {
                let info = self.read_named(&name).map(|file| file.info(&slot));
                ConflictCopy { name, slot, info }
            })
            .collect())
    }

    /// Puts the conflict copy `name` back in its slot, replacing the save there, and removes the copy.
    pub fn restore_conflict(&mut self, name: &str) -> Result<SaveInfo, SaveError> {
        let (slot, _, _) = parse_conflict_name(name).ok_or(SaveError::BadSlotName)?;
        let file = self.read_named(name)?;
        self.store
            .write(&slot, &file.to_json())
            .map_err(SaveError::Store)?;
        self.store.remove(name).map_err(SaveError::Store)?;
        Ok(file.info(&slot))
    }

    /// Removes the conflict copy `name`; `false` if there was none.
    pub fn delete_conflict(&mut self, name: &str) -> Result<bool, SaveError> {
        parse_conflict_name(name).ok_or(SaveError::BadSlotName)?;
        self.store.remove(name).map_err(SaveError::Store)
    }

    /// The save of this game stored under `name`, which may be an engine name.
    fn read_named(&self, name: &str) -> Result<SaveFile, SaveError> {
        let text = (self.store.read(name))
            .map_err(SaveError::Store)?
            .ok_or_else(|| SaveError::NotFound(name.into()))?;
        let file = SaveFile::from_json(&text)?;
        if file.game != G::NAME {
            return Err(SaveError::WrongGame {
                expected: G::NAME.into(),
                found: file.game,
            });
        }
        Ok(file)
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

/// A store shared between threads: the frame thread reads and loads, a writer thread writes, and a cloud sync
/// compares and replaces, each holding the store's lock only for one call. A separate sync lock lets one sync run
/// at a time.
#[cfg(feature = "std")]
pub struct SharedStore<S> {
    store: std::sync::Arc<std::sync::Mutex<S>>,
    sync: std::sync::Arc<std::sync::Mutex<()>>,
}

#[cfg(feature = "std")]
impl<S> Clone for SharedStore<S> {
    fn clone(&self) -> Self {
        SharedStore {
            store: self.store.clone(),
            sync: self.sync.clone(),
        }
    }
}

#[cfg(feature = "std")]
impl<S> SharedStore<S> {
    pub fn new(store: S) -> Self {
        SharedStore {
            store: std::sync::Arc::new(std::sync::Mutex::new(store)),
            sync: std::sync::Arc::default(),
        }
    }

    /// Runs `f` with the store locked, so a compare and a replace happen together.
    pub fn with<T>(&self, f: impl FnOnce(&mut S) -> Result<T, String>) -> Result<T, String> {
        f(&mut *self
            .store
            .lock()
            .map_err(|_| "the save store is poisoned".to_string())?)
    }

    /// Holds the sync lock, waiting for a sync already running.
    pub fn sync_lock(&self) -> std::sync::MutexGuard<'_, ()> {
        self.sync.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Holds the sync lock, or `None` while another sync runs.
    pub fn try_sync_lock(&self) -> Option<std::sync::MutexGuard<'_, ()>> {
        match self.sync.try_lock() {
            Ok(guard) => Some(guard),
            Err(std::sync::TryLockError::Poisoned(e)) => Some(e.into_inner()),
            Err(std::sync::TryLockError::WouldBlock) => None,
        }
    }
}

#[cfg(feature = "std")]
impl<S: SaveStore> SaveStore for SharedStore<S> {
    fn read(&self, slot: &str) -> Result<Option<String>, String> {
        self.with(|s| s.read(slot))
    }

    fn write(&mut self, slot: &str, text: &str) -> Result<(), String> {
        self.with(|s| s.write(slot, text))
    }

    fn remove(&mut self, slot: &str) -> Result<bool, String> {
        self.with(|s| s.remove(slot))
    }

    fn slots(&self) -> Result<Vec<String>, String> {
        self.with(|s| s.slots())
    }
}
