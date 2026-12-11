//! `ShapeLayer` (shapes and maps contract, fixed rule 3): IDs, live count, chunk lookups and the
//! cached layer hash. Lookups scan until SA-7 adds the spatial index.

use crate::coords::raw_pos;
use crate::shapes::*;
use crate::{ChunkCoord, TileCoord};
use fixed::{Fx, StateHash};
use game::{HashState, StateHasher};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, OnceLock};

/// Live shapes in one layer at once; IDs run to `u32::MAX - 1`.
pub const MAX_LIVE_SHAPES: usize = 1 << 20;

/// What an edit did to one shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeChange {
    Added(ShapeId),
    Removed(ShapeId),
    Replaced(ShapeId),
}

/// Tile chunks, half-open: `min <= c < end` per axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChunkBounds {
    pub min: ChunkCoord,
    pub end: ChunkCoord,
}

/// Immutable imported shapes shared by every layer built on them. Opaque until SM0-11.
#[derive(Debug)]
pub struct ShapeBase {
    _private: (),
}

/// The shapes of one layer.
#[derive(Clone, Debug, Default)]
pub struct ShapeLayer {
    #[expect(dead_code, reason = "the base's shapes arrive in SM0-11")]
    base: Option<Arc<ShapeBase>>,
    overlay: BTreeMap<ShapeId, Shape>,
    removed: BTreeSet<ShapeId>,
    high_water: u32,
    revision: u64,
    cache: OnceLock<StateHash>,
}

/// Equal content: the cache and the revision counter do not count.
impl PartialEq for ShapeLayer {
    fn eq(&self, other: &Self) -> bool {
        (self.high_water, &self.removed, &self.overlay)
            == (other.high_water, &other.removed, &other.overlay)
    }
}

impl Eq for ShapeLayer {}

impl ShapeLayer {
    pub fn new() -> ShapeLayer {
        ShapeLayer::default()
    }

    pub fn with_base(base: Arc<ShapeBase>) -> ShapeLayer {
        ShapeLayer {
            base: Some(base),
            ..ShapeLayer::default()
        }
    }

    /// Inserts at `high_water + 1`.
    pub fn insert(&mut self, shape: Shape) -> Result<(ShapeId, ShapeChange), ShapeError> {
        let id = ShapeId(
            self.high_water
                .checked_add(1)
                .ok_or(ShapeError::IdSpaceFull)?,
        );
        Ok((id, self.insert_with_id(id, shape)?))
    }

    /// Inserts at an ID above the high-water mark, which then becomes the mark.
    pub fn insert_with_id(&mut self, id: ShapeId, shape: Shape) -> Result<ShapeChange, ShapeError> {
        if id.0 <= self.high_water {
            return Err(ShapeError::InvalidId);
        }
        if id.0 == u32::MAX {
            return Err(ShapeError::IdSpaceFull);
        }
        if self.len() >= MAX_LIVE_SHAPES {
            return Err(ShapeError::TooManyShapes);
        }
        shape.validate()?;
        self.overlay.insert(id, shape);
        self.high_water = id.0;
        self.edited();
        Ok(ShapeChange::Added(id))
    }

    pub fn remove(&mut self, id: ShapeId) -> Result<ShapeChange, ShapeError> {
        self.overlay
            .remove(&id)
            .ok_or(ShapeError::UnknownShape(id))?;
        self.edited();
        Ok(ShapeChange::Removed(id))
    }

    pub fn get(&self, id: ShapeId) -> Option<&Shape> {
        self.overlay.get(&id)
    }

    /// Every shape in ascending ID.
    pub fn iter(&self) -> impl Iterator<Item = (ShapeId, &Shape)> {
        self.overlay.iter().map(|(&id, shape)| (id, shape))
    }

    pub fn len(&self) -> usize {
        self.overlay.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn high_water(&self) -> u32 {
        self.high_water
    }

    /// Counts edits; never hashed.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    fn edited(&mut self) {
        self.revision += 1;
        self.cache = OnceLock::new();
    }

    /// The tile chunks a shape's closed bounds touch.
    pub fn chunks(&self, id: ShapeId) -> Option<ChunkBounds> {
        let bounds = self.get(id)?.bounds();
        let chunk = |raw: [i64; 2]| {
            let unit = i64::from(Fx::ONE.raw());
            let tile = raw.map(|v| v.div_euclid(unit) as i32);
            TileCoord {
                x: tile[0],
                y: tile[1],
            }
            .split()
            .0
        };
        let (low, high) = (chunk(raw_pos(bounds.min())), chunk(raw_pos(bounds.max())));
        Some(ChunkBounds {
            min: low,
            end: ChunkCoord {
                x: high.x + 1,
                y: high.y + 1,
            },
        })
    }

    /// Shapes whose chunks meet `chunks`, ascending.
    pub fn shapes_touching(&self, chunks: ChunkBounds) -> Vec<ShapeId> {
        self.iter()
            .map(|(id, _)| id)
            .filter(|&id| {
                self.chunks(id).is_some_and(|own| {
                    own.min.x < chunks.end.x
                        && chunks.min.x < own.end.x
                        && own.min.y < chunks.end.y
                        && chunks.min.y < own.end.y
                })
            })
            .collect()
    }
}

/// The layer hash, cached until the next edit: the `SHP1` tag, the base reference (0 for none),
/// the high-water mark, the removed IDs and every overlay shape in order with lengths.
impl HashState for ShapeLayer {
    fn hash(&self, h: &mut StateHasher) {
        let cached = *self.cache.get_or_init(|| {
            let mut inner = StateHasher::new();
            inner.write_u32(u32::from_le_bytes(*b"SHP1"));
            inner.write_u32(0);
            inner.write_u32(self.high_water);
            inner.write(&self.removed.iter().map(|id| id.0).collect::<Vec<_>>());
            inner.write_u32(self.overlay.len() as u32);
            for (&id, shape) in &self.overlay {
                inner.write_u32(id.0);
                hash_shape(shape, &mut inner);
            }
            inner.finish()
        });
        h.write_u32(cached.a);
        h.write_u32(cached.b);
    }
}

fn hash_shape(shape: &Shape, h: &mut StateHasher) {
    h.write_u32(u32::from(shape.class.0));
    h.write_u32(u32::from(shape.flags.0));
    h.write_u32(shape.data);
    h.write_pos(shape.anchor);
    match &shape.geometry {
        ShapeGeometry::Polyline {
            points,
            closed,
            ghost,
        } => {
            h.write_u32(0);
            h.write(&**points);
            h.write(closed);
            h.write(ghost);
        }
        ShapeGeometry::Filled { outer, holes } => {
            h.write_u32(1);
            h.write(&**outer);
            h.write_u32(holes.len() as u32);
            holes.iter().for_each(|hole| h.write(&**hole));
        }
    }
}
