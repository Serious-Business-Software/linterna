//! `ChunkVault<T>` (shapes and maps contract, fixed rule 11): per-chunk game state that outlives
//! residency, saved and hashed sorted by chunk.

use crate::ChunkCoord;
use game::{HashState, StateHasher};
use serde::de::{DeserializeOwned, Error};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Values a game keeps per tile chunk, for example the entities of an unloaded chunk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChunkVault<T> {
    chunks: BTreeMap<ChunkCoord, T>,
}

impl<T> Default for ChunkVault<T> {
    fn default() -> Self {
        Self {
            chunks: BTreeMap::new(),
        }
    }
}

impl<T: Clone + Serialize + DeserializeOwned + HashState> ChunkVault<T> {
    pub fn new() -> Self {
        Self::default()
    }

    /// Stores `value` for `chunk` and returns what it held before.
    pub fn put(&mut self, chunk: ChunkCoord, value: T) -> Option<T> {
        self.chunks.insert(chunk, value)
    }

    /// Removes and returns the value for `chunk`.
    pub fn take(&mut self, chunk: ChunkCoord) -> Option<T> {
        self.chunks.remove(&chunk)
    }

    pub fn get(&self, chunk: ChunkCoord) -> Option<&T> {
        self.chunks.get(&chunk)
    }

    /// Every stored chunk, ascending.
    pub fn iter(&self) -> impl Iterator<Item = (ChunkCoord, &T)> {
        self.chunks.iter().map(|(&chunk, value)| (chunk, value))
    }

    pub fn len(&self) -> usize {
        self.chunks.len()
    }

    pub fn is_empty(&self) -> bool {
        self.chunks.is_empty()
    }
}

/// The `VLT1` tag, the count, then each chunk and its value in ascending order.
impl<T: HashState> HashState for ChunkVault<T> {
    fn hash(&self, h: &mut StateHasher) {
        h.write_u32(u32::from_le_bytes(*b"VLT1"));
        h.write(&self.chunks.len());
        for (chunk, value) in &self.chunks {
            h.write(&(chunk.x, chunk.y));
            value.hash(h);
        }
    }
}

/// Saved as a list of `(chunk, value)` pairs in ascending chunk order.
impl<T: Serialize> Serialize for ChunkVault<T> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.chunks.iter())
    }
}

/// Loading refuses unsorted or repeated chunks, so every save has one form.
impl<'de, T: Deserialize<'de>> Deserialize<'de> for ChunkVault<T> {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let pairs = Vec::<(ChunkCoord, T)>::deserialize(deserializer)?;
        if pairs.windows(2).any(|pair| pair[0].0 >= pair[1].0) {
            return Err(D::Error::custom("vault chunks must ascend without repeats"));
        }
        Ok(Self {
            chunks: pairs.into_iter().collect(),
        })
    }
}
