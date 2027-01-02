//! Autotiling: choose a tile variant for a cell from its neighbours, then write it to a [`TileMap`].
//!
//! ```
//! use std::collections::BTreeMap;
//! use world::{
//!     AutoTileMask, AutoTileRules, AutotileLayer, Chunk, ChunkCoord, TerrainRule, Tile,
//!     TileCoord, TileMap,
//! };
//!
//! fn empty(_: u32, _: ChunkCoord) -> Chunk {
//!     Chunk::filled(Tile::EMPTY)
//! }
//!
//! let mut rules = AutoTileRules::new(AutoTileMask::Edge);
//! rules.add_terrain(1, TerrainRule::new(BTreeMap::from([(0, 10), (15, 11)])));
//! let mut layer = AutotileLayer::new(rules);
//! let mut map = TileMap::new(0, 0, empty);
//! layer.set_terrain(&mut map, TileCoord { x: 0, y: 0 }, Some(1));
//! assert_eq!(map.get(TileCoord { x: 0, y: 0 }).id, 10);
//! ```

use std::collections::{BTreeMap, BTreeSet};

use game::StateHasher;
use serde::{Deserialize, Serialize};

use crate::{Tile, TileCoord, TileMap};

/// A terrain layer's value. Zero is a convenient "no terrain" marker.
pub type TerrainId = u16;

/// The neighbour mask a rule set uses to pick a variant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AutoTileMask {
    /// Four cardinal neighbours: north, east, south, west (16 variants).
    Edge,
    /// Eight neighbours reduced to the standard 47 valid blob cases.
    Blob,
    /// Four diagonal corners: north-west, north-east, south-east, south-west (16 variants).
    Wang,
}

impl AutoTileMask {
    /// The variant index for a raw mask.
    pub fn index(self, mask: u8) -> u8 {
        match self {
            Self::Edge | Self::Wang => mask & 15,
            Self::Blob => blob_index(mask),
        }
    }
}

/// The four cardinal neighbours, in north, east, south, west bit order.
pub fn edge_mask(same: [bool; 4]) -> u8 {
    same.into_iter()
        .enumerate()
        .fold(0, |mask, (bit, set)| mask | (u8::from(set) << bit))
}

/// The eight neighbours, in north, north-east, east, south-east, south, south-west, west, north-west order.
pub fn blob_mask(same: [bool; 8]) -> u8 {
    same.into_iter()
        .enumerate()
        .fold(0, |mask, (bit, set)| mask | (u8::from(set) << bit))
}

/// The four diagonal neighbours, in north-west, north-east, south-east, south-west bit order.
pub fn wang_mask(same: [bool; 4]) -> u8 {
    same.into_iter()
        .enumerate()
        .fold(0, |mask, (bit, set)| mask | (u8::from(set) << bit))
}

/// Clears a diagonal bit unless both of its adjacent cardinal bits are set.
///
/// A blob mask has 256 bit patterns but only 47 describe a connected neighbourhood, because a
/// diagonal tile cannot attach to another tile across a missing side.
pub const fn reduce_blob(mask: u8) -> u8 {
    let mut out = mask;
    if out & (1 | 4) != 1 | 4 {
        out &= !2;
    }
    if out & (4 | 16) != 4 | 16 {
        out &= !8;
    }
    if out & (16 | 64) != 16 | 64 {
        out &= !32;
    }
    if out & (64 | 1) != 64 | 1 {
        out &= !128;
    }
    out
}

const fn make_blob_masks() -> [u8; 47] {
    let mut out = [0; 47];
    let mut count = 0;
    let mut mask = 0u16;
    while mask <= 255 {
        let value = mask as u8;
        if reduce_blob(value) == value {
            out[count] = value;
            count += 1;
        }
        mask += 1;
    }
    out
}

/// The 47 canonical blob masks, in ascending numeric order.
pub const BLOB_MASKS: [u8; 47] = make_blob_masks();

// The place of every raw mask in `BLOB_MASKS`. `reduce_blob` only clears bits, so a mask that is not
// canonical takes the place of a smaller one, which is already in the table.
const BLOB_INDICES: [u8; 256] = {
    let mut table = [0; 256];
    let mut next = 0;
    let mut i = 0;
    while i < table.len() {
        let reduced = reduce_blob(i as u8) as usize;
        if reduced == i {
            table[i] = next;
            next += 1;
        } else {
            table[i] = table[reduced];
        }
        i += 1;
    }
    table
};

/// The index into a blob rule's variants for a raw eight-neighbour mask.
pub const fn blob_index(mask: u8) -> u8 {
    BLOB_INDICES[mask as usize]
}

/// One terrain's variants and connection choices.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerrainRule {
    /// Other terrains that count as the same terrain for masking, such as tall grass with grass.
    pub connects: BTreeSet<TerrainId>,
    /// Variant tile IDs keyed by the mask index for the rule set's mask.
    pub variants: BTreeMap<u8, u16>,
    /// Whether every variant is solid.
    pub solid: bool,
    /// Whether every variant is opaque.
    pub opaque: bool,
}

impl TerrainRule {
    /// A rule with the given variant IDs and non-solid, non-opaque tiles.
    pub fn new(variants: BTreeMap<u8, u16>) -> Self {
        Self {
            connects: BTreeSet::new(),
            variants,
            solid: false,
            opaque: false,
        }
    }

    /// Adds another terrain that connects to this one.
    pub fn connects(mut self, other: TerrainId) -> Self {
        self.connects.insert(other);
        self
    }

    /// Sets the solid and opaque flags written with every variant.
    pub fn flags(mut self, solid: bool, opaque: bool) -> Self {
        self.solid = solid;
        self.opaque = opaque;
        self
    }
}

/// A mask kind and the rules for each terrain in a layer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutoTileRules {
    pub mask: AutoTileMask,
    pub terrains: BTreeMap<TerrainId, TerrainRule>,
}

impl AutoTileRules {
    /// An empty rule set for one mask kind.
    pub fn new(mask: AutoTileMask) -> Self {
        Self {
            mask,
            terrains: BTreeMap::new(),
        }
    }

    /// Inserts or replaces a terrain rule.
    pub fn add_terrain(&mut self, terrain: TerrainId, rule: TerrainRule) {
        self.terrains.insert(terrain, rule);
    }

    /// A builder form of [`Self::add_terrain`].
    pub fn with_terrain(mut self, terrain: TerrainId, rule: TerrainRule) -> Self {
        self.add_terrain(terrain, rule);
        self
    }
}

/// A terrain layer that writes autotiled variants into a [`TileMap`].
///
/// [`Self::apply`] recomputes every cell it has touched, while [`Self::set_terrain`] recomputes
/// only the edited cell and its eight neighbours.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutotileLayer {
    rules: AutoTileRules,
    terrain: BTreeMap<TileCoord, TerrainId>,
    written: BTreeSet<TileCoord>,
}

impl AutotileLayer {
    /// A layer with no terrain cells yet.
    pub fn new(rules: AutoTileRules) -> Self {
        Self {
            rules,
            terrain: BTreeMap::new(),
            written: BTreeSet::new(),
        }
    }

    /// The rule set this layer applies.
    pub fn rules(&self) -> &AutoTileRules {
        &self.rules
    }

    /// The terrain at a cell, or `None` for an empty cell.
    pub fn terrain(&self, coord: TileCoord) -> Option<TerrainId> {
        self.terrain.get(&coord).copied()
    }

    /// The whole terrain layer, in coordinate order.
    pub fn terrain_map(&self) -> &BTreeMap<TileCoord, TerrainId> {
        &self.terrain
    }

    /// Sets or clears one cell, then recomputes it and its eight neighbours.
    ///
    /// Returns the previous terrain value.
    pub fn set_terrain(
        &mut self,
        map: &mut TileMap,
        coord: TileCoord,
        terrain: Option<TerrainId>,
    ) -> Option<TerrainId> {
        let previous = match terrain {
            Some(terrain) => self.terrain.insert(coord, terrain),
            None => self.terrain.remove(&coord),
        };
        let mut dirty = BTreeSet::new();
        dirty.insert(coord);
        for (dx, dy) in NEIGHBOURS {
            if let Some(neighbour) = offset(coord, dx, dy) {
                dirty.insert(neighbour);
            }
        }
        self.refresh(map, dirty);
        previous
    }

    /// Replaces the whole terrain layer, then applies it. Cells that lose terrain are cleared.
    pub fn replace_terrain(&mut self, map: &mut TileMap, terrain: BTreeMap<TileCoord, TerrainId>) {
        self.terrain = terrain;
        self.apply(map);
    }

    /// Recomputes every cell that has terrain or touches terrain, plus every cell this layer
    /// has written before. This is the deterministic full rebuild.
    pub fn apply(&mut self, map: &mut TileMap) {
        let mut dirty = self.written.clone();
        for &coord in self.terrain.keys() {
            dirty.insert(coord);
            for (dx, dy) in NEIGHBOURS {
                if let Some(neighbour) = offset(coord, dx, dy) {
                    dirty.insert(neighbour);
                }
            }
        }
        self.refresh(map, dirty);
    }

    /// Writes the layer's terrain and rules to a state hasher.
    #[expect(
        clippy::should_implement_trait,
        reason = "Uses the engine's StateHasher"
    )]
    pub fn hash(&self, h: &mut StateHasher) {
        h.write_u32(0x4155544f);
        h.write_u32(match self.rules.mask {
            AutoTileMask::Edge => 0,
            AutoTileMask::Blob => 1,
            AutoTileMask::Wang => 2,
        });
        h.write_u32(self.rules.terrains.len() as u32);
        for (&terrain, rule) in &self.rules.terrains {
            h.write_u32(u32::from(terrain));
            h.write_u32(u32::from(rule.solid));
            h.write_u32(u32::from(rule.opaque));
            h.write_u32(rule.connects.len() as u32);
            for &other in &rule.connects {
                h.write_u32(u32::from(other));
            }
            h.write_u32(rule.variants.len() as u32);
            for (&index, &tile) in &rule.variants {
                h.write_u32(u32::from(index));
                h.write_u32(u32::from(tile));
            }
        }
        h.write_u32(self.terrain.len() as u32);
        for (&coord, &terrain) in &self.terrain {
            h.write_i32(coord.x);
            h.write_i32(coord.y);
            h.write_u32(u32::from(terrain));
        }
    }

    fn refresh(&mut self, map: &mut TileMap, dirty: BTreeSet<TileCoord>) {
        for coord in dirty {
            match self.tile_at(coord) {
                Some(tile) => {
                    if map.get(coord) != tile {
                        map.set(coord, tile);
                    }
                    self.written.insert(coord);
                }
                None => {
                    if self.written.remove(&coord) {
                        map.set(coord, Tile::EMPTY);
                    }
                }
            }
        }
    }

    fn tile_at(&self, coord: TileCoord) -> Option<Tile> {
        let terrain = self.terrain.get(&coord).copied()?;
        let rule = self.rules.terrains.get(&terrain)?;
        let same = |dx, dy| {
            offset(coord, dx, dy)
                .and_then(|neighbour| self.terrain.get(&neighbour).copied())
                .is_some_and(|other| other == terrain || rule.connects.contains(&other))
        };
        let mask = match self.rules.mask {
            AutoTileMask::Edge => edge_mask([same(0, -1), same(1, 0), same(0, 1), same(-1, 0)]),
            AutoTileMask::Blob => blob_mask([
                same(0, -1),
                same(1, -1),
                same(1, 0),
                same(1, 1),
                same(0, 1),
                same(-1, 1),
                same(-1, 0),
                same(-1, -1),
            ]),
            AutoTileMask::Wang => wang_mask([same(-1, -1), same(1, -1), same(1, 1), same(-1, 1)]),
        };
        let id = rule.variants.get(&self.rules.mask.index(mask)).copied()?;
        Some(Tile {
            id,
            solid: rule.solid,
            opaque: rule.opaque,
        })
    }
}

const NEIGHBOURS: [(i8, i8); 8] = [
    (0, -1),
    (1, -1),
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
];

fn offset(coord: TileCoord, dx: i8, dy: i8) -> Option<TileCoord> {
    Some(TileCoord {
        x: coord.x.checked_add(i32::from(dx))?,
        y: coord.y.checked_add(i32::from(dy))?,
    })
}
