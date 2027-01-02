use std::cell::{Ref, RefCell};
use std::collections::{BTreeMap, VecDeque};
use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::{CHUNK_SIZE, ChunkCoord, TileBase, TileCoord};

/// How many generated chunks a map keeps by default.
pub const DEFAULT_CHUNK_CACHE: usize = 64;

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

/// A square of tiles. It saves as `{"runs": [[count, id, flags], ...]}`: runs of equal
/// tiles in row-major order, with `flags` bit 0 for solid and bit 1 for opaque. Older saves
/// that list every tile (`{"tiles": [[tile; 16]; 16]}`) still load.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chunk {
    pub(crate) tiles: [[Tile; CHUNK_SIZE]; CHUNK_SIZE],
}

const CHUNK_TILES: usize = CHUNK_SIZE * CHUNK_SIZE;

#[derive(Serialize)]
struct ChunkRuns {
    runs: Vec<(u16, u16, u8)>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum SavedChunk {
    Runs {
        runs: Vec<(u16, u16, u8)>,
    },
    Tiles {
        tiles: Box<[[Tile; CHUNK_SIZE]; CHUNK_SIZE]>,
    },
}

impl Serialize for Chunk {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut runs: Vec<(u16, u16, u8)> = Vec::new();
        for tile in self.tiles.iter().flatten() {
            let flags = u8::from(tile.solid) | (u8::from(tile.opaque) << 1);
            match runs.last_mut() {
                Some((count, id, f)) if (*id, *f) == (tile.id, flags) => *count += 1,
                _ => runs.push((1, tile.id, flags)),
            }
        }
        ChunkRuns { runs }.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Chunk {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let runs = match SavedChunk::deserialize(deserializer)? {
            SavedChunk::Tiles { tiles } => return Ok(Self { tiles: *tiles }),
            SavedChunk::Runs { runs } => runs,
        };
        let mut tiles = [[Tile::EMPTY; CHUNK_SIZE]; CHUNK_SIZE];
        let mut at = 0usize;
        for (count, id, flags) in runs {
            if count == 0 || flags > 3 || at + usize::from(count) > CHUNK_TILES {
                return Err(serde::de::Error::custom(
                    "a chunk run needs a positive count, flags 0 to 3 and at most 256 tiles in all",
                ));
            }
            let tile = Tile {
                id,
                solid: flags & 1 != 0,
                opaque: flags & 2 != 0,
            };
            for i in at..at + usize::from(count) {
                tiles[i / CHUNK_SIZE][i % CHUNK_SIZE] = tile;
            }
            at += usize::from(count);
        }
        if at != CHUNK_TILES {
            return Err(serde::de::Error::custom(format!(
                "a chunk's runs cover {at} tiles, not 256"
            )));
        }
        Ok(Self { tiles })
    }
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

#[derive(Default)]
struct ChunkCache {
    chunks: BTreeMap<ChunkCoord, Chunk>,
    // Evict in insertion order so a pan toward smaller coordinates
    // does not repeatedly evict the leading edge of the viewport.
    order: VecDeque<ChunkCoord>,
}

impl ChunkCache {
    fn trim(&mut self, keep: usize) {
        while self.order.len() > keep {
            let oldest = self.order.pop_front().unwrap();
            self.chunks.remove(&oldest);
        }
    }
}

pub struct TileMap {
    pub(crate) id: u64,
    pub(crate) seed: u32,
    pub(crate) generator_id: u32,
    generate: ChunkGenerator,
    pub(crate) base: Option<Arc<TileBase>>,
    pub(crate) edits: BTreeMap<ChunkCoord, Chunk>,
    cache: RefCell<ChunkCache>,
    cache_capacity: usize,
    pub(crate) revision: u64,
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
            base: self.base.clone(),
            revision: self.revision,
            cache_capacity: self.cache_capacity,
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
            base: None,
            edits: BTreeMap::new(),
            cache: RefCell::default(),
            cache_capacity: DEFAULT_CHUNK_CACHE,
            revision: 0,
        }
    }

    /// Builds a map from a whole grid a game generated, such as a cave or a dungeon.
    /// `tiles` holds rows of `width` tiles, top row first, placed with the first tile at
    /// `(0, 0)` and y growing down the rows. Every tile outside the grid comes from
    /// `generate`, and tiles that differ from it are stored as edits, so the map saves
    /// and restores with `diff` and `from_diff` like any other.
    ///
    /// # Panics
    ///
    /// When `tiles` is not empty and is not a whole number of rows of `width`.
    pub fn from_grid(
        seed: u32,
        generator_id: u32,
        generate: ChunkGenerator,
        width: u32,
        tiles: &[Tile],
    ) -> Self {
        let mut map = Self::new(seed, generator_id, generate);
        if tiles.is_empty() {
            return map;
        }
        let width = width as usize;
        assert!(
            width > 0 && tiles.len().is_multiple_of(width),
            "a grid must hold whole rows of {width} tiles, got {}",
            tiles.len()
        );
        for (y, row) in tiles.chunks(width).enumerate() {
            for (x, &tile) in row.iter().enumerate() {
                let at = TileCoord {
                    x: i32::try_from(x).expect("grid width fits in i32"),
                    y: i32::try_from(y).expect("grid height fits in i32"),
                };
                if map.get(at) != tile {
                    map.set(at, tile);
                }
            }
        }
        map
    }

    /// Keeps up to `chunks` generated chunks (at least one) instead of the default 64, so a
    /// large world read over wide areas, such as a town-sized map, does not generate the same
    /// chunks again and again. Generation stays a pure function, so this changes only speed.
    pub fn with_chunk_cache(mut self, chunks: usize) -> Self {
        self.cache_capacity = chunks.max(1);
        self.cache.get_mut().trim(self.cache_capacity);
        self
    }

    /// How many generated chunks the map keeps.
    pub fn chunk_cache(&self) -> usize {
        self.cache_capacity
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
                .unwrap_or_else(|| self.beneath(coord, Chunk::clone))
        })
    }

    pub fn get(&self, coord: TileCoord) -> Tile {
        let (chunk, local) = coord.split();
        self.read_chunk(chunk, |data| data.get(local).unwrap())
    }

    /// Borrow the effective chunk, including edits, without copying its tiles.
    pub(crate) fn read_chunk<R>(&self, chunk: ChunkCoord, read: impl FnOnce(&Chunk) -> R) -> R {
        match self.edits.get(&chunk) {
            Some(edited) => read(edited),
            None => self.beneath(chunk, read),
        }
    }

    pub fn set(&mut self, coord: TileCoord, tile: Tile) -> Tile {
        self.revision = self.revision.wrapping_add(1);
        let (chunk, local) = coord.split();
        if let Some(edited) = self.edits.get_mut(&chunk) {
            let previous = edited.set(local, tile).unwrap();
            // A stored chunk always differs from the one beneath, and only a tile that comes back to
            // what is beneath can end that.
            if previous != tile
                && self.beneath(chunk, |below| {
                    below.get(local) == Some(tile) && self.edits[&chunk] == *below
                })
            {
                self.edits.remove(&chunk);
            }
            return previous;
        }

        let mut edited = self.beneath(chunk, Chunk::clone);
        let previous = edited.set(local, tile).unwrap();
        if previous != tile {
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

    /// The chunk under the edits: the base's when it has one, else the generator's.
    pub(crate) fn beneath<R>(&self, coord: ChunkCoord, read: impl FnOnce(&Chunk) -> R) -> R {
        match self.base.as_ref().and_then(|base| base.chunk(coord)) {
            Some(chunk) => read(chunk),
            None => read(&self.generated(coord)),
        }
    }

    fn generated(&self, coord: ChunkCoord) -> Ref<'_, Chunk> {
        if let Ok(chunk) = Ref::filter_map(self.cache.borrow(), |cache| cache.chunks.get(&coord)) {
            return chunk;
        }
        let chunk = (self.generate)(self.seed, coord);
        {
            let mut cache = self.cache.borrow_mut();
            cache.trim(self.cache_capacity - 1);
            cache.chunks.insert(coord, chunk);
            cache.order.push_back(coord);
        }
        Ref::map(self.cache.borrow(), |cache| &cache.chunks[&coord])
    }
}
