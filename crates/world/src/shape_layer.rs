//! `ShapeLayer` (shapes and maps contract, fixed rule 3): IDs, live count, chunk lookups, saves
//! and the cached layer hash. Lookups scan until SA-7 adds the spatial index.

use crate::coords::raw_pos;
use crate::shapes::*;
use crate::{ChunkCoord, TileCoord};
use fixed::{Fx, StateHash, Vec2Fx, WorldPos};
use game::{HashState, StateHasher};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, OnceLock};

/// Live shapes in one layer at once; IDs run to `u32::MAX - 1`.
pub const MAX_LIVE_SHAPES: usize = 1 << 20;
const DIFF_VERSION: u32 = 1;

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

/// A save's reference to its base: the base's content hash and byte length.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "(u32, u32, u64)", into = "(u32, u32, u64)")]
pub struct BaseRef {
    pub hash: StateHash,
    pub len: u64,
}

impl From<(u32, u32, u64)> for BaseRef {
    fn from((a, b, len): (u32, u32, u64)) -> Self {
        BaseRef {
            hash: StateHash { a, b },
            len,
        }
    }
}

impl From<BaseRef> for (u32, u32, u64) {
    fn from(base: BaseRef) -> Self {
        (base.hash.a, base.hash.b, base.len)
    }
}

/// A layer save (version 1): the base reference, the high-water mark, the removed base IDs and
/// the overlay shapes, all sorted.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShapeLayerDiff {
    pub version: u32,
    pub base: Option<BaseRef>,
    pub high_water: u32,
    pub removed: Vec<ShapeId>,
    pub shapes: Vec<(ShapeId, Shape)>,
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

    pub fn diff(&self) -> ShapeLayerDiff {
        ShapeLayerDiff {
            version: DIFF_VERSION,
            base: None,
            high_water: self.high_water,
            removed: self.removed.iter().copied().collect(),
            shapes: self
                .overlay
                .iter()
                .map(|(&id, shape)| (id, shape.clone()))
                .collect(),
        }
    }

    /// Loads a save after checking every rule; a base that does not match is `BaseMismatch`.
    pub fn from_diff(
        diff: ShapeLayerDiff,
        base: Option<Arc<ShapeBase>>,
    ) -> Result<ShapeLayer, ShapeError> {
        if diff.base.is_some() || base.is_some() {
            return Err(ShapeError::BaseMismatch);
        }
        let ids = diff.shapes.iter().map(|(id, _)| id.0);
        let sorted = diff.shapes.windows(2).all(|pair| pair[0].0 < pair[1].0);
        if diff.version != DIFF_VERSION
            || !diff.removed.is_empty()
            || !sorted
            || diff.high_water == u32::MAX
            || ids.clone().any(|id| id == 0 || id > diff.high_water)
        {
            return Err(ShapeError::InvalidDiff);
        }
        if diff.shapes.len() > MAX_LIVE_SHAPES {
            return Err(ShapeError::TooManyShapes);
        }
        for (_, shape) in &diff.shapes {
            shape.validate()?;
        }
        Ok(ShapeLayer {
            high_water: diff.high_water,
            overlay: diff.shapes.into_iter().collect(),
            ..ShapeLayer::default()
        })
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

type RawRing = Vec<[i32; 2]>;
type RawGhosts = [Option<[i32; 2]>; 2];

/// The saved form of a shape: raw integers, validated on load.
#[derive(Serialize, Deserialize)]
struct ShapeRepr {
    class: u16,
    flags: u16,
    data: u32,
    anchor: [[i32; 2]; 2],
    polyline: Option<(RawRing, bool, RawGhosts)>,
    filled: Option<(RawRing, Vec<RawRing>)>,
}

fn raw(v: &Vec2Fx) -> [i32; 2] {
    [v.x.raw(), v.y.raw()]
}

fn ring(points: &[[i32; 2]]) -> Arc<[Vec2Fx]> {
    points
        .iter()
        .map(|&[x, y]| Vec2Fx::new(Fx(x), Fx(y)))
        .collect()
}

impl Serialize for Shape {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let (polyline, filled) = match &self.geometry {
            ShapeGeometry::Polyline {
                points,
                closed,
                ghost,
            } => (
                Some((
                    points.iter().map(raw).collect(),
                    *closed,
                    ghost.map(|g| g.as_ref().map(raw)),
                )),
                None,
            ),
            ShapeGeometry::Filled { outer, holes } => {
                let holes = holes.iter().map(|h| h.iter().map(raw).collect()).collect();
                (None, Some((outer.iter().map(raw).collect(), holes)))
            }
        };
        let anchor = [self.anchor.chunk, self.anchor.local.map(Fx::raw)];
        let repr = ShapeRepr {
            class: self.class.0,
            flags: self.flags.0,
            data: self.data,
            anchor,
            polyline,
            filled,
        };
        repr.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Shape {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Shape, D::Error> {
        let repr = ShapeRepr::deserialize(deserializer)?;
        let geometry = match (repr.polyline, repr.filled) {
            (Some((points, closed, ghost)), None) => {
                let ghost = ghost.map(|g| g.map(|[x, y]| Vec2Fx::new(Fx(x), Fx(y))));
                ShapeGeometry::Polyline {
                    points: ring(&points),
                    closed,
                    ghost,
                }
            }
            (None, Some((outer, holes))) => ShapeGeometry::Filled {
                outer: ring(&outer),
                holes: holes.iter().map(|h| ring(h)).collect(),
            },
            _ => return Err(serde::de::Error::custom("a shape is a polyline or filled")),
        };
        let [chunk, local] = repr.anchor;
        let anchor = WorldPos {
            chunk,
            local: local.map(Fx),
        };
        let shape = Shape {
            class: ShapeClass(repr.class),
            flags: ShapeFlags(repr.flags),
            data: repr.data,
            anchor,
            geometry,
        };
        shape.validate().map_err(serde::de::Error::custom)?;
        Ok(shape)
    }
}
