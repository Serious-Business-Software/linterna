use crate::bytes::{ClipBytes, sha256_bytes};
use crate::error::VideoError;

struct Entry {
    key: u16,
    used: u64,
    bytes: Box<dyn ClipBytes>,
}

/// Bounded store of open clips keyed by clip index, capped at `cap`; inserting past the cap closes the
/// least recently used entry. Shared by the store, the frame cache and the worker.
pub struct ClipStore {
    cap: usize,
    clock: u64,
    entries: Vec<Entry>,
}

impl ClipStore {
    /// An empty store that holds at most `cap` clips.
    pub fn new(cap: usize) -> ClipStore {
        ClipStore {
            cap,
            clock: 0,
            entries: Vec::new(),
        }
    }

    /// Number of open clips.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether no clip is open.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Inserts `bytes` under `key` and returns the clip it closes: the clip it replaced at the same key, or
    /// the least recently used clip when the store is full. A `cap` of 0 stores nothing and returns `bytes`.
    pub fn insert(&mut self, key: u16, bytes: Box<dyn ClipBytes>) -> Option<Box<dyn ClipBytes>> {
        self.clock += 1;
        let used = self.clock;
        if let Some(index) = self.entries.iter().position(|e| e.key == key) {
            let old = std::mem::replace(&mut self.entries[index].bytes, bytes);
            self.entries[index].used = used;
            return Some(old);
        }
        if self.cap == 0 {
            return Some(bytes);
        }
        let evicted = if self.entries.len() >= self.cap {
            let oldest = self
                .entries
                .iter()
                .enumerate()
                .min_by_key(|(_, e)| e.used)
                .map(|(i, _)| i)?;
            Some(self.entries.remove(oldest).bytes)
        } else {
            None
        };
        self.entries.push(Entry { key, used, bytes });
        evicted
    }

    /// The clip at `key`, marked most recently used.
    pub fn get_mut(&mut self, key: u16) -> Option<&mut dyn ClipBytes> {
        let index = self.entries.iter().position(|e| e.key == key)?;
        self.clock += 1;
        self.entries[index].used = self.clock;
        Some(&mut *self.entries[index].bytes)
    }

    /// Removes the clip at `key`, returning it.
    pub fn remove(&mut self, key: u16) -> Option<Box<dyn ClipBytes>> {
        let index = self.entries.iter().position(|e| e.key == key)?;
        Some(self.entries.remove(index).bytes)
    }
}

/// Streaming SHA-256 of `bytes` checked against the recorded lowercase hex digest: `Ok(())` when equal,
/// `HashMismatch` otherwise.
pub fn verify_hash(bytes: &mut dyn ClipBytes, expected: &str) -> Result<(), VideoError> {
    let got = sha256_bytes(bytes)?;
    if got.eq_ignore_ascii_case(expected) {
        Ok(())
    } else {
        Err(VideoError::HashMismatch(format!(
            "expected {expected}, got {got}"
        )))
    }
}
