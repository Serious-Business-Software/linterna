use std::collections::BTreeSet;
use std::sync::Arc;

use game::StateHasher;

use crate::shapes::BaseRef;
use serde::{Deserialize, Serialize, Serializer};

use crate::tile_base::chunk_words;
use crate::{Chunk, ChunkCoord, ChunkGenerator, TileBase, TileMap, TileMapDiffV2};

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
    /// A based save loaded with a different base, or a base given to an edited map.
    BaseMismatch,
    TooManyBaseChunks,
}

fn changes<'a>(chunks: impl Iterator<Item = (&'a ChunkCoord, &'a Chunk)>) -> Vec<ChunkChange> {
    let change = |(&coord, chunk): (&ChunkCoord, &Chunk)| ChunkChange {
        coord,
        chunk: chunk.clone(),
    };
    chunks.map(change).collect()
}

/// Every chunk is valid and listed once.
fn check_chunks(chunks: &[ChunkChange]) -> Result<(), DiffError> {
    let mut seen = BTreeSet::new();
    for change in chunks {
        if !change.coord.is_valid() {
            return Err(DiffError::InvalidChunk(change.coord));
        }
        if !seen.insert(change.coord) {
            return Err(DiffError::DuplicateChunk(change.coord));
        }
    }
    Ok(())
}

impl TileMap {
    /// A version 1 save. On a based map every base chunk is written out as an edit too, so the
    /// save loads without the base.
    pub fn diff(&self) -> TileMapDiff {
        let mut chunks = self
            .base
            .as_ref()
            .map(|base| base.chunks().clone())
            .unwrap_or_default();
        chunks.extend(
            self.edits
                .iter()
                .map(|(&coord, chunk)| (coord, chunk.clone())),
        );
        TileMapDiff {
            version: DIFF_VERSION,
            seed: self.seed,
            generator_id: self.generator_id,
            chunks: changes(chunks.iter()),
        }
    }

    /// Puts a base between the generator and the edits; only on a map with no edits yet.
    pub fn with_base(mut self, base: Arc<TileBase>) -> Result<TileMap, DiffError> {
        if !self.edits.is_empty() || self.base.is_some() {
            return Err(DiffError::BaseMismatch);
        }
        self.base = Some(base);
        self.revision = self.revision.wrapping_add(1);
        Ok(self)
    }

    pub fn base(&self) -> Option<&Arc<TileBase>> {
        self.base.as_ref()
    }

    /// A based map's save: the base reference and the edits. `None` for an unbased map.
    pub fn based_diff(&self) -> Option<TileMapDiffV2> {
        Some(TileMapDiffV2 {
            version: 2,
            base: self.base.as_ref()?.reference(),
            seed: self.seed,
            generator_id: self.generator_id,
            chunks: changes(self.edits.iter()),
        })
    }

    /// Loads a based save onto `base`, keeping an edit only where it differs from the base or
    /// the generator.
    pub fn from_based_diff(
        diff: TileMapDiffV2,
        base: Arc<TileBase>,
        generator_id: u32,
        generate: ChunkGenerator,
    ) -> Result<TileMap, DiffError> {
        if diff.version != 2 {
            return Err(DiffError::UnsupportedVersion(diff.version));
        }
        if diff.base != base.reference() {
            return Err(DiffError::BaseMismatch);
        }
        if diff.generator_id != generator_id {
            return Err(DiffError::GeneratorMismatch);
        }
        check_chunks(&diff.chunks)?;
        let mut map = Self::new(diff.seed, generator_id, generate).with_base(base)?;
        for ChunkChange { coord, chunk } in diff.chunks {
            if map.beneath(coord, |below| chunk != *below) {
                map.edits.insert(coord, chunk);
            }
        }
        Ok(map)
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
        check_chunks(&diff.chunks)?;

        let mut map = Self::new(diff.seed, generator_id, generate);
        for ChunkChange { coord, chunk } in diff.chunks {
            if chunk != generate(diff.seed, coord) {
                map.edits.insert(coord, chunk);
            }
        }
        Ok(map)
    }

    /// Writes the canonical map state to the game's ordered hasher: `WOR1` for an unbased map,
    /// `WOR2` with the base reference before the seed for a based one.
    #[expect(
        clippy::should_implement_trait,
        reason = "Uses the engine's StateHasher"
    )]
    pub fn hash(&self, h: &mut StateHasher) {
        match &self.base {
            None => h.write_u32(0x574f5231),
            Some(base) => {
                h.write_u32(0x574f5232);
                let BaseRef { hash, len } = base.reference();
                h.write_u32(hash.a);
                h.write_u32(hash.b);
                h.write(&len);
            }
        }
        h.write_u32(self.seed);
        h.write_u32(self.generator_id);
        let count = self.edits.len() as u64;
        h.write_u32(count as u32);
        h.write_u32((count >> 32) as u32);
        for (coord, chunk) in &self.edits {
            h.write_i32(coord.x);
            h.write_i32(coord.y);
            chunk_words(chunk).for_each(|word| h.write_u32(word));
        }
    }
}

impl Serialize for TileMap {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.based_diff() {
            Some(based) => based.serialize(serializer),
            None => self.diff().serialize(serializer),
        }
    }
}

impl game::HashState for TileMap {
    fn hash(&self, h: &mut StateHasher) {
        TileMap::hash(self, h);
    }
}
