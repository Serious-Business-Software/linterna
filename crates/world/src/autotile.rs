//! Autotiling: mask functions and per-terrain rules for choosing a tile variant.
//!
//! The rules describe which tile IDs to use for each neighbour mask. A layer that applies them
//! to a [`crate::TileMap`] is added on top of these building blocks.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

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

/// The index into a blob rule's variants for a raw eight-neighbour mask.
pub fn blob_index(mask: u8) -> u8 {
    let reduced = reduce_blob(mask);
    let mut index = 0;
    while index < BLOB_MASKS.len() {
        if BLOB_MASKS[index] == reduced {
            return index as u8;
        }
        index += 1;
    }
    0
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
