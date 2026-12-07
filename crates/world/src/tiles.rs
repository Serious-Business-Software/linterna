use std::cell::{Ref, RefCell};
use std::collections::BTreeMap;
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::{CHUNK_SIZE, ChunkCoord, TileCoord};

const CACHE_CAPACITY: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tile {
    pub id: u16,
    pub solid: bool,
    pub opaque: bool,
}

impl Tile {
    pub const EMPTY: Self = Self {
        id: 0,
        solid: false,
        opaque: false,
    };
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chunk {
    pub(crate) tiles: [[Tile; CHUNK_SIZE]; CHUNK_SIZE],
}

impl Chunk {
    pub fn filled(tile: Tile) -> Self {
        Self {
            tiles: [[tile; CHUNK_SIZE]; CHUNK_SIZE],
        }
    }

    pub fn get(&self, [x, y]: [u8; 2]) -> Option<Tile> {
        self.tiles.get(y as usize)?.get(x as usize).copied()
    }

    pub fn set(&mut self, [x, y]: [u8; 2], tile: Tile) -> Option<Tile> {
        let cell = self.tiles.get_mut(y as usize)?.get_mut(x as usize)?;
        Some(std::mem::replace(cell, tile))
    }
}

/// A pure function of the world seed and the chunk coordinates.
pub type ChunkGenerator = fn(u32, ChunkCoord) -> Chunk;

/// Hands out cache identities. An identity only keys a `DistanceScratch` snapshot together
/// with the map's revision. It is never saved, hashed or compared, so it cannot affect a
/// simulation. A clone takes a fresh one because a clone edited apart from its source can
/// reach the same revision with different tiles.
static NEXT_MAP_ID: AtomicU64 = AtomicU64::new(1);

pub struct TileMap {
    pub(crate) id: u64,
    pub(crate) seed: u32,
    pub(crate) generator_id: u32,
    generate: ChunkGenerator,
    pub(crate) edits: BTreeMap<ChunkCoord, Chunk>,
    cache: RefCell<BTreeMap<ChunkCoord, Chunk>>,
    revision: u64,
}

impl fmt::Debug for TileMap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TileMap")
            .field("seed", &self.seed)
            .field("generator_id", &self.generator_id)
            .field("edit_keys", &self.edits.keys())
            .finish()
    }
}

impl Clone for TileMap {
    fn clone(&self) -> Self {
        Self {
            edits: self.edits.clone(),
            revision: self.revision,
            ..Self::new(self.seed, self.generator_id, self.generate)
        }
    }
}

impl TileMap {
    pub fn new(seed: u32, generator_id: u32, generate: ChunkGenerator) -> Self {
        Self {
            id: NEXT_MAP_ID.fetch_add(1, Ordering::Relaxed),
            seed,
            generator_id,
            generate,
            edits: BTreeMap::new(),
            cache: RefCell::new(BTreeMap::new()),
            revision: 0,
        }
    }

    pub fn generator_id(&self) -> u32 {
        self.generator_id
    }

    /// A counter that changes on every edit, so caches keyed on the map can notice them.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn chunk(&self, coord: ChunkCoord) -> Option<Chunk> {
        coord.is_valid().then(|| {
            self.edits
                .get(&coord)
                .cloned()
                .unwrap_or_else(|| self.generated(coord).clone())
        })
    }

    pub fn get(&self, coord: TileCoord) -> Tile {
        let (chunk, local) = coord.split();
        match self.edits.get(&chunk) {
            Some(edited) => edited.get(local).unwrap(),
            None => self.generated(chunk).get(local).unwrap(),
        }
    }

    pub fn set(&mut self, coord: TileCoord, tile: Tile) -> Tile {
        self.revision = self.revision.wrapping_add(1);
        let (chunk, local) = coord.split();
        let edited = self.edits.remove(&chunk);
        let base = self.generated(chunk);
        let mut edited = edited.unwrap_or_else(|| base.clone());
        let previous = edited.set(local, tile).unwrap();
        let changed = edited != *base;
        drop(base);
        if changed {
            self.edits.insert(chunk, edited);
        }
        previous
    }

    pub fn chunks_near(
        &self,
        point: TileCoord,
        radius: u8,
    ) -> impl Iterator<Item = (ChunkCoord, Chunk)> + '_ {
        point
            .split()
            .0
            .nearby(radius)
            .map(|coord| (coord, self.chunk(coord).unwrap()))
    }

    fn generated(&self, coord: ChunkCoord) -> Ref<'_, Chunk> {
        if !self.cache.borrow().contains_key(&coord) {
            let chunk = (self.generate)(self.seed, coord);
            let mut cache = self.cache.borrow_mut();
            if cache.len() == CACHE_CAPACITY {
                cache.pop_first();
            }
            cache.insert(coord, chunk);
        }
        Ref::map(self.cache.borrow(), |cache| &cache[&coord])
    }
}
