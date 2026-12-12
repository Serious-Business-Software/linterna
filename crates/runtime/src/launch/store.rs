//! Profile stores: one JSON document per game, replaced atomically, set aside (never replacing an older set-aside)
//! when it cannot be read.

use crate::saves::SaveSlots;
use std::io::ErrorKind;

/// The most set-aside copies a save-slot store keeps for one game; past this a set-aside fails (and saving stops)
/// instead of searching on.
pub const MAX_ASIDES: u32 = 1000;

/// Where a host keeps one game's profile: one JSON document.
pub trait ProfileStore {
    /// The saved document: `Ok(None)` if nothing is saved (an empty value counts as nothing), `Ok(Some(Err(why)))`
    /// if something is saved but is not text (it is unreadable and gets set aside), and `Err(why)` if the store
    /// cannot be read at all.
    fn load(&self) -> Result<Option<Result<String, String>>, String>;
    /// Replaces the saved document in one step: a reader sees the old document or the new one, never part of one.
    fn save(&mut self, json: &str) -> Result<(), String>;
    /// Moves the saved document out of the way under a name no later save or set-aside replaces.
    fn set_aside(&mut self) -> Result<(), String>;
}

/// The slot name for `game`'s profile: `linterna-profile-` and the name with every byte outside letters, digits,
/// `_` and `-` replaced by `_`, so games sharing a saves folder never share a profile.
pub fn profile_slot(game: &str) -> String {
    let name: String = game
        .chars()
        .map(|c| match c {
            'a'..='z' | 'A'..='Z' | '0'..='9' | '_' | '-' => c,
            _ => '_',
        })
        .collect();
    format!("linterna-profile-{name}")
}

/// The name of the `n`th set-aside copy (from 1) of `name`: `name-unreadable`, then `name-unreadable-2` and so on.
pub(crate) fn aside_name(name: &str, n: u32) -> String {
    match n {
        1 => format!("{name}-unreadable"),
        n => format!("{name}-unreadable-{n}"),
    }
}

/// The desktop and iOS store: one save slot, written through a temporary file, a sync and a rename.
pub struct SlotProfile {
    slots: SaveSlots,
    slot: String,
}

impl SlotProfile {
    /// `game`'s profile ([`profile_slot`]) among `slots`.
    pub fn new(slots: SaveSlots, game: &str) -> SlotProfile {
        SlotProfile {
            slot: profile_slot(game),
            slots,
        }
    }

    /// The slot's file.
    pub fn path(&self) -> std::path::PathBuf {
        self.slots.dir().join(format!("{}.json", self.slot))
    }
}

impl ProfileStore for SlotProfile {
    fn load(&self) -> Result<Option<Result<String, String>>, String> {
        let path = self.path();
        match std::fs::read(&path) {
            Ok(bytes) if bytes.is_empty() => Ok(None),
            Ok(bytes) => Ok(Some(
                String::from_utf8(bytes).map_err(|_| format!("{} is not text", path.display())),
            )),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("reading {}: {e}", path.display())),
        }
    }

    fn save(&mut self, json: &str) -> Result<(), String> {
        self.slots
            .write_bytes(&self.slot, json.as_bytes())
            .map_err(|e| format!("{e:#}"))
    }

    fn set_aside(&mut self) -> Result<(), String> {
        let path = self.path();
        let mut free = None;
        for n in 1..=MAX_ASIDES {
            let candidate = (self.slots.dir()).join(format!("{}.json", aside_name(&self.slot, n)));
            match std::fs::symlink_metadata(&candidate) {
                Ok(_) => continue,
                Err(e) if e.kind() == ErrorKind::NotFound => {
                    free = Some(candidate);
                    break;
                }
                Err(e) => {
                    return Err(format!(
                        "looking for a free name beside {}: {e}",
                        path.display()
                    ));
                }
            }
        }
        let free = free.ok_or_else(|| {
            format!(
                "{MAX_ASIDES} set-aside copies of {} already",
                path.display()
            )
        })?;
        match std::fs::rename(&path, &free) {
            Err(e) if e.kind() != ErrorKind::NotFound => {
                Err(format!("moving {} aside: {e}", path.display()))
            }
            _ => Ok(()),
        }
    }
}

/// In-memory storage with injectable failures, for tests and hosts without storage.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MemoryProfile {
    /// The saved bytes, if any.
    pub text: Option<Vec<u8>>,
    /// Every set-aside copy, oldest first.
    pub aside: Vec<Vec<u8>>,
    /// How many saves were written.
    pub writes: u32,
    /// Fail every `load` as unreadable storage.
    pub fail_load: bool,
    /// Fail every `save`.
    pub fail_save: bool,
    /// Fail every `set_aside`.
    pub fail_aside: bool,
}

impl ProfileStore for MemoryProfile {
    fn load(&self) -> Result<Option<Result<String, String>>, String> {
        if self.fail_load {
            return Err("storage unavailable".into());
        }
        Ok(self.text.as_ref().filter(|t| !t.is_empty()).map(|bytes| {
            String::from_utf8(bytes.clone()).map_err(|_| "the profile is not text".to_string())
        }))
    }

    fn save(&mut self, json: &str) -> Result<(), String> {
        if self.fail_save {
            return Err("storage full".into());
        }
        self.text = Some(json.as_bytes().to_vec());
        self.writes += 1;
        Ok(())
    }

    fn set_aside(&mut self) -> Result<(), String> {
        if self.fail_aside {
            return Err("cannot move the profile aside".into());
        }
        self.aside.extend(self.text.take());
        Ok(())
    }
}
