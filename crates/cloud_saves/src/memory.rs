//! A backend in memory, shared by its handles: two handles to one store act as two devices on one account.

use crate::{Capabilities, CloudBackend, CloudError, Expect, RemoteSlot, SlotMeta, Version};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

static STORES: AtomicU64 = AtomicU64::new(1);

#[derive(Default)]
struct Store {
    slots: BTreeMap<(String, String), (RemoteSlot, Vec<u8>)>,
    writes: u64,
}

/// An in-memory backend for tests and examples. Clones are handles to the same store.
#[derive(Clone)]
pub struct MemoryBackend {
    id: u64,
    caps: Capabilities,
    store: Arc<Mutex<Store>>,
}

impl Default for MemoryBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl MemoryBackend {
    /// An empty store with conditional writes and no limits.
    pub fn new() -> Self {
        MemoryBackend {
            id: STORES.fetch_add(1, Ordering::Relaxed),
            caps: Capabilities {
                conditional_writes: true,
                max_bytes: None,
                max_slots: None,
            },
            store: Arc::default(),
        }
    }

    /// The same store, with these limits on this handle's writes.
    pub fn with_limits(mut self, max_bytes: Option<u64>, max_slots: Option<u32>) -> Self {
        self.caps.max_bytes = max_bytes;
        self.caps.max_slots = max_slots;
        self
    }

    /// The same store, ignoring every [`Expect`] on this handle, like a backend without conditional writes.
    pub fn without_conditional_writes(mut self) -> Self {
        self.caps.conditional_writes = false;
        self
    }

    fn store(&self) -> Result<std::sync::MutexGuard<'_, Store>, CloudError> {
        self.store
            .lock()
            .map_err(|_| CloudError::Other("the memory store is poisoned".into()))
    }
}

fn key(game: &str, slot: &str) -> (String, String) {
    (game.to_owned(), slot.to_owned())
}

impl CloudBackend for MemoryBackend {
    fn id(&self) -> String {
        format!("memory:{}", self.id)
    }

    fn capabilities(&self) -> Capabilities {
        self.caps
    }

    fn list(&mut self, game: &str) -> Result<Vec<RemoteSlot>, CloudError> {
        let store = self.store()?;
        Ok(store
            .slots
            .iter()
            .filter(|((g, _), _)| g == game)
            .map(|(_, (remote, _))| remote.clone())
            .collect())
    }

    fn download(
        &mut self,
        game: &str,
        slot: &str,
    ) -> Result<Option<(RemoteSlot, Vec<u8>)>, CloudError> {
        Ok(self.store()?.slots.get(&key(game, slot)).cloned())
    }

    fn upload(
        &mut self,
        game: &str,
        slot: &str,
        bytes: &[u8],
        meta: &SlotMeta,
        expect: &Expect,
    ) -> Result<RemoteSlot, CloudError> {
        let caps = self.caps;
        let mut store = self.store()?;
        if let Some(max) = caps.max_bytes.filter(|&max| bytes.len() as u64 > max) {
            return Err(CloudError::TooLarge { max });
        }
        let current = store.slots.get(&key(game, slot)).map(|(r, _)| r.clone());
        if caps.conditional_writes {
            let ok = match (expect, &current) {
                (Expect::Absent, None) => true,
                (Expect::Version(v), Some(cur)) => &cur.version == v,
                _ => false,
            };
            if !ok {
                return Err(CloudError::Conflict { current });
            }
        }
        let live_here = current.as_ref().is_some_and(|c| !c.meta.tombstone);
        if let Some(max) = caps.max_slots
            && !meta.tombstone
            && !live_here
        {
            let live = store
                .slots
                .iter()
                .filter(|((g, _), (r, _))| g == game && !r.meta.tombstone)
                .count();
            if live >= max as usize {
                return Err(CloudError::SlotLimit);
            }
        }
        store.writes += 1;
        let remote = RemoteSlot {
            slot: slot.to_owned(),
            version: Version(format!("m{}", store.writes)),
            meta: meta.clone(),
        };
        store
            .slots
            .insert(key(game, slot), (remote.clone(), bytes.to_vec()));
        Ok(remote)
    }

    fn remove(&mut self, game: &str, slot: &str, expect: &Version) -> Result<(), CloudError> {
        let conditional = self.caps.conditional_writes;
        let mut store = self.store()?;
        let current = store.slots.get(&key(game, slot)).map(|(r, _)| r.clone());
        match &current {
            Some(cur) if !cur.meta.tombstone => Err(CloudError::Other(format!(
                "{slot} holds a save, not a tombstone"
            ))),
            Some(cur) if !conditional || &cur.version == expect => {
                store.slots.remove(&key(game, slot));
                Ok(())
            }
            _ => Err(CloudError::Conflict { current }),
        }
    }
}
