//! `TileBase` (shapes and maps contract, fixed rule 11): immutable imported chunks between a
//! map's generator and its edits, saved by reference to their content hash.

use std::collections::BTreeMap;
use std::sync::Arc;

use fixed::StateHash;
use game::StateHasher;
use serde::{Deserialize, Serialize};

use crate::shapes::BaseRef;
use crate::state::{ChunkChange, DiffError};
use crate::{CHUNK_SIZE, Chunk, ChunkCoord};

/// The most chunks one base holds: 256 MiB in memory.
pub const MAX_BASE_CHUNKS: usize = 262_144;

/// Immutable chunks shared by every map built on them, about 1 KiB per chunk in memory.
#[derive(Clone, Debug)]
pub struct TileBase {
    chunks: Arc<BTreeMap<ChunkCoord, Chunk>>,
    reference: BaseRef,
}

/// Bases compare by content hash and byte length only.
impl PartialEq for TileBase {
    fn eq(&self, other: &Self) -> bool {
        self.reference == other.reference
    }
}

impl Eq for TileBase {}

/// The word a tile writes to hashes: id, then solid in bit 16 and opaque in bit 17.
pub(crate) fn chunk_words(chunk: &Chunk) -> impl Iterator<Item = u32> + '_ {
    chunk.tiles.iter().flatten().map(|tile| {
        u32::from(tile.id) | (u32::from(tile.solid) << 16) | (u32::from(tile.opaque) << 17)
    })
}

impl TileBase {
    /// Builds a base. Its canonical bytes are the `TBS1` tag, the chunk count as a `u64`, then
    /// each chunk's coordinates and tile words in ascending order, all little-endian words; the
    /// content hash folds exactly those words.
    pub fn new(chunks: BTreeMap<ChunkCoord, Chunk>) -> Result<TileBase, DiffError> {
        if chunks.len() > MAX_BASE_CHUNKS {
            return Err(DiffError::TooManyBaseChunks);
        }
        if let Some(&coord) = chunks.keys().find(|coord| !coord.is_valid()) {
            return Err(DiffError::InvalidChunk(coord));
        }
        let mut h = StateHasher::new();
        h.write_u32(u32::from_le_bytes(*b"TBS1"));
        h.write(&(chunks.len() as u64));
        for (coord, chunk) in &chunks {
            h.write_i32(coord.x);
            h.write_i32(coord.y);
            chunk_words(chunk).for_each(|word| h.write_u32(word));
        }
        let per_chunk = 4 * (2 + CHUNK_SIZE * CHUNK_SIZE) as u64;
        let len = 12 + per_chunk * chunks.len() as u64;
        Ok(TileBase {
            chunks: Arc::new(chunks),
            reference: BaseRef {
                hash: h.finish(),
                len,
            },
        })
    }

    pub fn content_hash(&self) -> StateHash {
        self.reference.hash
    }

    pub fn byte_len(&self) -> u64 {
        self.reference.len
    }

    pub(crate) fn reference(&self) -> BaseRef {
        self.reference
    }

    pub(crate) fn chunk(&self, coord: ChunkCoord) -> Option<&Chunk> {
        self.chunks.get(&coord)
    }

    pub(crate) fn chunks(&self) -> &BTreeMap<ChunkCoord, Chunk> {
        &self.chunks
    }
}

/// A based map's save (version 2): the base reference and the edits, never the base's chunks.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TileMapDiffV2 {
    pub version: u32,
    pub base: BaseRef,
    pub seed: u32,
    pub generator_id: u32,
    pub chunks: Vec<ChunkChange>,
}
