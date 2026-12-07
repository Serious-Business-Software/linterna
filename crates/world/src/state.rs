use std::collections::BTreeSet;

use game::StateHasher;
use serde::{Deserialize, Serialize, Serializer};

use crate::{Chunk, ChunkCoord, ChunkGenerator, TileMap};

const DIFF_VERSION: u32 = 1;

fn legacy_diff_version() -> u32 {
    1
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChunkChange {
    pub coord: ChunkCoord,
    pub chunk: Chunk,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TileMapDiff {
    #[serde(default = "legacy_diff_version")]
    pub version: u32,
    pub seed: u32,
    pub generator_id: u32,
    pub chunks: Vec<ChunkChange>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiffError {
    UnsupportedVersion(u32),
    GeneratorMismatch,
    InvalidChunk(ChunkCoord),
    DuplicateChunk(ChunkCoord),
}

impl TileMap {
    pub fn diff(&self) -> TileMapDiff {
        TileMapDiff {
            version: DIFF_VERSION,
            seed: self.seed,
            generator_id: self.generator_id,
            chunks: self
                .edits
                .iter()
                .map(|(&coord, chunk)| ChunkChange {
                    coord,
                    chunk: chunk.clone(),
                })
                .collect(),
        }
    }

    pub fn from_diff(
        diff: TileMapDiff,
        generator_id: u32,
        generate: ChunkGenerator,
    ) -> Result<Self, DiffError> {
        if diff.version != DIFF_VERSION {
            return Err(DiffError::UnsupportedVersion(diff.version));
        }
        if diff.generator_id != generator_id {
            return Err(DiffError::GeneratorMismatch);
        }
        let mut seen = BTreeSet::new();
        for change in &diff.chunks {
            if !change.coord.is_valid() {
                return Err(DiffError::InvalidChunk(change.coord));
            }
            if !seen.insert(change.coord) {
                return Err(DiffError::DuplicateChunk(change.coord));
            }
        }

        let mut map = Self::new(diff.seed, generator_id, generate);
        for ChunkChange { coord, chunk } in diff.chunks {
            if chunk != generate(diff.seed, coord) {
                map.edits.insert(coord, chunk);
            }
        }
        Ok(map)
    }

    /// Writes the canonical map state to the game's ordered hasher.
    #[expect(
        clippy::should_implement_trait,
        reason = "Uses the engine's StateHasher"
    )]
    pub fn hash(&self, h: &mut StateHasher) {
        h.write_u32(0x574f5231);
        h.write_u32(self.seed);
        h.write_u32(self.generator_id);
        let count = self.edits.len() as u64;
        h.write_u32(count as u32);
        h.write_u32((count >> 32) as u32);
        for (coord, chunk) in &self.edits {
            h.write_i32(coord.x);
            h.write_i32(coord.y);
            for tile in chunk.tiles.iter().flatten() {
                let word = u32::from(tile.id)
                    | (u32::from(tile.solid) << 16)
                    | (u32::from(tile.opaque) << 17);
                h.write_u32(word);
            }
        }
    }
}

impl Serialize for TileMap {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.diff().serialize(serializer)
    }
}

impl game::HashState for TileMap {
    fn hash(&self, h: &mut StateHasher) {
        TileMap::hash(self, h);
    }
}
