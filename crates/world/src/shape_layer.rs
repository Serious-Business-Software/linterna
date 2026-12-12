//! `ShapeLayer` (shapes and maps contract, fixed rule 3): IDs, live count, chunk lookups, saves
//! and the cached layer hash. Spatial lookups go through `ShapeIndex`: one built once per base and
//! shared, one kept for the overlay.

use crate::coords::raw_pos;
use crate::geometry::WorldAabb;
use crate::shape_index::ShapeIndex;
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChunkBounds {
    pub min: ChunkCoord,
    pub end: ChunkCoord,
}

/// Immutable imported shapes shared by every layer built on them.
#[derive(Clone, Debug)]
pub struct ShapeBase {
    shapes: Arc<BTreeMap<ShapeId, Shape>>,
    reference: BaseRef,
    index: Arc<ShapeIndex>,
}

/// Bases compare by content hash and byte length only.
impl PartialEq for ShapeBase {
    fn eq(&self, other: &Self) -> bool {
        self.reference == other.reference
    }
}

impl Eq for ShapeBase {}

impl ShapeBase {
    /// Builds a base from shapes in any order. Its canonical bytes are the `SBS1` tag, the shape
    /// count, then each shape's ID and words (`shape_words`) in ascending ID, all little-endian
    /// `u32`s; the content hash folds exactly those words.
    pub fn new(shapes: Vec<(ShapeId, Shape)>) -> Result<ShapeBase, ShapeError> {
        if shapes.len() > MAX_LIVE_SHAPES {
            return Err(ShapeError::TooManyShapes);
        }
        let mut sorted = BTreeMap::new();
        for (id, shape) in shapes {
            if id.0 == 0 || id.0 == u32::MAX {
                return Err(ShapeError::InvalidId);
            }
            shape.validate()?;
            if sorted.insert(id, shape).is_some() {
                return Err(ShapeError::DuplicateId(id));
            }
        }
        let mut words = vec![u32::from_le_bytes(*b"SBS1"), sorted.len() as u32];
        for (id, shape) in &sorted {
            words.push(id.0);
            shape_words(shape, &mut words);
        }
        let mut h = StateHasher::new();
        words.iter().for_each(|&word| h.write_u32(word));
        let reference = BaseRef {
            hash: h.finish(),
            len: 4 * words.len() as u64,
        };
        let mut index = ShapeIndex::default();
        sorted
            .iter()
            .for_each(|(&id, shape)| index.insert(id, shape.bounds()));
        Ok(ShapeBase {
            shapes: Arc::new(sorted),
            reference,
            index: Arc::new(index),
        })
    }

    pub fn content_hash(&self) -> StateHash {
        self.reference.hash
    }

    pub fn byte_len(&self) -> u64 {
        self.reference.len
    }

    fn top(&self) -> u32 {
        self.shapes.keys().next_back().map_or(0, |id| id.0)
    }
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
    base: Option<Arc<ShapeBase>>,
    overlay: BTreeMap<ShapeId, Shape>,
    removed: BTreeSet<ShapeId>,
    high_water: u32,
    revision: u64,
    cache: OnceLock<StateHash>,
    /// The overlay's shapes only; never compared or saved.
    index: ShapeIndex,
}

/// Equal content: the cache and the revision counter do not count.
impl PartialEq for ShapeLayer {
    fn eq(&self, other: &Self) -> bool {
        (
            self.reference(),
            self.high_water,
            &self.removed,
            &self.overlay,
        ) == (
            other.reference(),
            other.high_water,
            &other.removed,
            &other.overlay,
        )
    }
}

impl Eq for ShapeLayer {}

impl ShapeLayer {
    pub fn new() -> ShapeLayer {
        ShapeLayer::default()
    }

    /// A layer starting with the base's shapes, its high-water mark at the base's largest ID.
    pub fn with_base(base: Arc<ShapeBase>) -> ShapeLayer {
        ShapeLayer {
            high_water: base.top(),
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
        self.index.insert(id, shape.bounds());
        self.overlay.insert(id, shape);
        self.high_water = id.0;
        self.edited();
        Ok(ShapeChange::Added(id))
    }

    /// Removes a shape; a base shape is recorded as removed and the base is never touched.
    pub fn remove(&mut self, id: ShapeId) -> Result<ShapeChange, ShapeError> {
        if self.get(id).is_none() {
            return Err(ShapeError::UnknownShape(id));
        }
        if let Some(shape) = self.overlay.remove(&id) {
            self.index.remove(id, shape.bounds());
        }
        if self.base_shape(id).is_some() {
            self.removed.insert(id);
        }
        self.edited();
        Ok(ShapeChange::Removed(id))
    }

    /// Puts new geometry under a live shape's ID.
    pub(crate) fn replace(&mut self, id: ShapeId, shape: Shape) -> Result<ShapeChange, ShapeError> {
        if self.get(id).is_none() {
            return Err(ShapeError::UnknownShape(id));
        }
        shape.validate()?;
        if let Some(old) = self.overlay.remove(&id) {
            self.index.remove(id, old.bounds());
        }
        self.index.insert(id, shape.bounds());
        self.overlay.insert(id, shape);
        self.edited();
        Ok(ShapeChange::Replaced(id))
    }

    fn base_shape(&self, id: ShapeId) -> Option<&Shape> {
        self.base.as_ref()?.shapes.get(&id)
    }

    fn reference(&self) -> Option<BaseRef> {
        self.base.as_ref().map(|base| base.reference)
    }

    /// The overlay first, then the base unless removed.
    pub fn get(&self, id: ShapeId) -> Option<&Shape> {
        let base = || self.base_shape(id).filter(|_| !self.removed.contains(&id));
        self.overlay.get(&id).or_else(base)
    }

    /// Every shape in ascending ID, base and overlay merged.
    pub fn iter(&self) -> impl Iterator<Item = (ShapeId, &Shape)> {
        let base = self.base.iter().flat_map(|base| base.shapes.iter());
        let kept = base.filter(|(id, _)| !self.removed.contains(id));
        let merged: BTreeMap<ShapeId, &Shape> = kept
            .chain(&self.overlay)
            .map(|(&id, shape)| (id, shape))
            .collect();
        merged.into_iter()
    }

    /// Overlay shapes above the base's largest ID are new, so only those below it are scanned.
    pub fn len(&self) -> usize {
        let Some(base) = &self.base else {
            return self.overlay.len();
        };
        let below = self.overlay.range(..=ShapeId(base.top()));
        let replaced = below
            .filter(|&(id, _)| base.shapes.contains_key(id))
            .count();
        self.overlay.len() + base.shapes.len() - self.removed.len() - replaced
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

    /// The live shapes whose closed bounds meet the closed raw box, ascending, from the base index
    /// (removed IDs drop out, replaced ones resolve to the overlay) and the overlay index.
    pub(crate) fn candidates(&self, min: [i64; 2], max: [i64; 2]) -> Vec<(ShapeId, &Shape)> {
        let mut ids = BTreeSet::new();
        self.index_candidates(min, max, &mut ids);
        let meets = |b: WorldAabb| (0..2).all(|k| b.min[k] <= max[k] && min[k] <= b.max[k]);
        ids.into_iter()
            .filter_map(|id| self.get(id).map(|shape| (id, shape)))
            .filter(|(_, shape)| meets(shape.bounds()))
            .collect()
    }

    /// Index candidates for a closed raw box from the base and the overlay, and the index nodes
    /// visited finding them.
    fn index_candidates(&self, min: [i64; 2], max: [i64; 2], ids: &mut BTreeSet<ShapeId>) -> u64 {
        let base = self
            .base
            .as_ref()
            .map_or(0, |b| b.index.candidates(min, max, ids));
        base + self.index.candidates(min, max, ids)
    }

    /// How many index nodes (occupied cells and the IDs they hold, base and overlay) a query over
    /// `area` visits before its exact tests, for operation-count benchmarks.
    #[doc(hidden)]
    pub fn index_visits(&self, area: WorldAabb) -> u64 {
        self.index_candidates(area.min, area.max, &mut BTreeSet::new())
    }

    /// Shapes whose chunks meet `chunks`, ascending.
    pub fn shapes_touching(&self, chunks: ChunkBounds) -> Vec<ShapeId> {
        let unit = i64::from(Fx::ONE.raw()) * crate::CHUNK_SIZE as i64;
        let min = [chunks.min.x, chunks.min.y].map(|v| i64::from(v) * unit);
        let max = [chunks.end.x, chunks.end.y].map(|v| i64::from(v) * unit - 1);
        if min[0] > max[0] || min[1] > max[1] {
            return Vec::new();
        }
        self.candidates(min, max)
            .into_iter()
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

    /// Filled shapes holding the point, boundary included and holes excluded, ascending.
    pub fn point_query(
        &self,
        at: WorldPos,
        filter: &ShapeFilter,
    ) -> Result<Vec<ShapeId>, ShapeError> {
        let raw = raw_pos(at);
        let found = self.candidates(raw, raw).into_iter();
        let hits = found.filter(|(_, shape)| filter.matches(shape) && shape.contains(raw));
        Ok(hits.map(|(id, _)| id).collect())
    }

    /// Every shape whose geometry touches the closed area, ascending. A side over
    /// `MAX_REGION_SIDE` or more than `MAX_REGION_RESULTS` matches is `QueryLimit`.
    pub fn region(
        &self,
        area: WorldAabb,
        filter: &ShapeFilter,
    ) -> Result<Vec<ShapeId>, ShapeError> {
        let side = i64::from(MAX_REGION_SIDE.raw());
        if (0..2).any(|k| area.max[k] - area.min[k] > side) {
            return Err(ShapeError::QueryLimit);
        }
        let found = self.candidates(area.min, area.max).into_iter();
        let hits =
            found.filter(|(_, shape)| filter.matches(shape) && shape.touches(area.min, area.max));
        let hits: Vec<ShapeId> = hits.map(|(id, _)| id).collect();
        if hits.len() > MAX_REGION_RESULTS {
            return Err(ShapeError::QueryLimit);
        }
        Ok(hits)
    }

    /// The first boundary a ray meets (rule 4), ties broken by time, shape, ring and segment. A
    /// ray starting strictly inside a filled shape hits it at time zero with no normal.
    pub fn raycast(
        &self,
        start: WorldPos,
        delta: Vec2Fx,
        filter: &ShapeFilter,
    ) -> Result<Option<ShapeHit>, ShapeError> {
        self.sweep(&geom::Convex::circle(Fx::ZERO), start, delta, filter)
    }

    /// The first boundary a convex probe, placed relative to `start`, meets along `delta` (rule
    /// 4); a probe whose centre starts strictly inside a filled shape hits it at time zero.
    pub fn shape_cast(
        &self,
        probe: &geom::Convex,
        start: WorldPos,
        delta: Vec2Fx,
        filter: &ShapeFilter,
    ) -> Result<Option<ShapeHit>, ShapeError> {
        self.sweep(probe, start, delta, filter)
    }

    /// Whether the closed segment from `start` to `end` meets no `OPAQUE` shape: a ray from
    /// `start` that hits nothing, so a viewer inside an opaque filled shape sees nothing. A
    /// segment longer than `MAX_SHAPE_QUERY` is `QueryLimit`.
    pub fn line_of_sight(&self, start: WorldPos, end: WorldPos) -> Result<bool, ShapeError> {
        let (from, to) = (raw_pos(start), raw_pos(end));
        let gap = [0, 1].map(|k| to[k] - from[k]);
        let limit = i128::from(MAX_SHAPE_QUERY.raw());
        if gap.iter().map(|&d| i128::from(d).pow(2)).sum::<i128>() > limit * limit {
            return Err(ShapeError::QueryLimit);
        }
        let delta = Vec2Fx::new(Fx(gap[0] as i32), Fx(gap[1] as i32));
        let opaque = ShapeFilter {
            require: ShapeFlags::OPAQUE,
            ..ShapeFilter::ALL
        };
        Ok(self.raycast(start, delta, &opaque)?.is_none())
    }

    /// Sweeps `probe` (placed relative to `start`) over every matching shape's stitched boundary
    /// runs with `geom::segment_cast` in that shape's anchor frame, as physics casts the same runs
    /// as chains; the kernels are translation-invariant, so times and normals agree.
    pub(crate) fn sweep(
        &self,
        probe: &geom::Convex,
        start: WorldPos,
        delta: Vec2Fx,
        filter: &ShapeFilter,
    ) -> Result<Option<ShapeHit>, ShapeError> {
        let wide = |v: Fx| i128::from(v.raw());
        let limit = wide(MAX_SHAPE_QUERY);
        if wide(delta.x).pow(2) + wide(delta.y).pow(2) > limit * limit {
            return Err(ShapeError::QueryLimit);
        }
        let origin = raw_pos(start);
        let (low, high) = probe.bounds();
        let step = [delta.x, delta.y].map(|v| i64::from(v.raw()));
        let reach = |p: Vec2Fx, k: usize| origin[k] + i64::from([p.x, p.y][k].raw());
        let min = [0, 1].map(|k| reach(low, k) + step[k].min(0));
        let max = [0, 1].map(|k| reach(high, k) + step[k].max(0));
        let centre = [0, 1].map(|k| reach(probe.center(), k));
        let key = |hit: &ShapeHit| (hit.toi, hit.shape, hit.ring, hit.segment);
        let mut best: Option<ShapeHit> = None;
        let mut offer = |hit: ShapeHit| {
            if best.as_ref().is_none_or(|known| key(&hit) < key(known)) {
                best = Some(hit);
            }
        };
        for (id, shape) in self.candidates(min, max) {
            if !filter.matches(shape) {
                continue;
            }
            if shape.side(centre) == geom::RingSide::Inside {
                offer(ShapeHit {
                    toi: Fx::ZERO,
                    shape: id,
                    ring: 0,
                    segment: 0,
                    normal: None,
                });
            }
            let anchor = raw_pos(shape.anchor);
            let shift = |k: usize| Fx((origin[k] - anchor[k]) as i32);
            let moved = probe.translate(Vec2Fx::new(shift(0), shift(1)));
            for run in self.boundary(id).unwrap_or_default() {
                let segments = geom::chain_segments(&run.points, run.closed, run.ghost, run.sided);
                for (segment, index) in segments.iter().zip(run.first_segment..) {
                    if let Some(hit) = geom::segment_cast(&moved, segment, delta) {
                        offer(ShapeHit {
                            toi: hit.toi,
                            shape: id,
                            ring: run.ring,
                            segment: index,
                            normal: hit.normal,
                        });
                    }
                }
            }
        }
        Ok(best)
    }

    pub fn diff(&self) -> ShapeLayerDiff {
        ShapeLayerDiff {
            version: DIFF_VERSION,
            base: self.reference(),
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
        if diff.base != base.as_ref().map(|base| base.reference) {
            return Err(ShapeError::BaseMismatch);
        }
        let mut layer = ShapeLayer {
            base,
            ..ShapeLayer::default()
        };
        let ids = diff.shapes.iter().map(|(id, _)| id.0);
        let sorted = diff.shapes.windows(2).all(|pair| pair[0].0 < pair[1].0);
        let removed_sorted = diff.removed.windows(2).all(|pair| pair[0] < pair[1]);
        if diff.version != DIFF_VERSION
            || !sorted
            || !removed_sorted
            || diff.high_water == u32::MAX
            || diff.high_water < layer.high_water()
            || ids.clone().any(|id| id == 0 || id > diff.high_water)
            || diff
                .removed
                .iter()
                .any(|&id| layer.base_shape(id).is_none())
            || diff
                .shapes
                .iter()
                .any(|(id, _)| diff.removed.binary_search(id).is_ok())
        {
            return Err(ShapeError::InvalidDiff);
        }
        if diff.shapes.len() > MAX_LIVE_SHAPES {
            return Err(ShapeError::TooManyShapes);
        }
        for (_, shape) in &diff.shapes {
            shape.validate()?;
        }
        layer.high_water = diff.high_water;
        layer.removed = diff.removed.into_iter().collect();
        layer.overlay = diff.shapes.into_iter().collect();
        for (&id, shape) in &layer.overlay {
            layer.index.insert(id, shape.bounds());
        }
        if layer.len() > MAX_LIVE_SHAPES {
            return Err(ShapeError::TooManyShapes);
        }
        Ok(layer)
    }
}

/// The layer hash, cached until the next edit: the `SHP1` tag, the base reference (0, or 1 then
/// the hash words and length), the high-water mark, the removed IDs and every overlay shape in order with lengths.
impl HashState for ShapeLayer {
    fn hash(&self, h: &mut StateHasher) {
        let cached = *self.cache.get_or_init(|| {
            let mut inner = StateHasher::new();
            inner.write_u32(u32::from_le_bytes(*b"SHP1"));
            match self.reference() {
                None => inner.write_u32(0),
                Some(BaseRef { hash, len }) => {
                    inner.write_u32(1);
                    inner.write_u32(hash.a);
                    inner.write_u32(hash.b);
                    inner.write(&len);
                }
            }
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
    let mut words = Vec::new();
    shape_words(shape, &mut words);
    words.iter().for_each(|&word| h.write_u32(word));
}

/// A shape's canonical words: class, flags, data, the anchor's chunk and local words, then 0 and
/// the points, closed flag and ghosts of a polyline, or 1 and the outer ring and holes of a filled
/// shape, every sequence led by its length and every absent ghost by a 0.
fn shape_words(shape: &Shape, out: &mut Vec<u32>) {
    let points = |out: &mut Vec<u32>, ring: &[Vec2Fx]| {
        out.push(ring.len() as u32);
        ring.iter()
            .for_each(|p| out.extend(raw(p).map(|v| v as u32)));
    };
    out.extend([
        u32::from(shape.class.0),
        u32::from(shape.flags.0),
        shape.data,
    ]);
    out.extend(shape.anchor.chunk.map(|v| v as u32));
    out.extend(shape.anchor.local.map(|v| v.raw() as u32));
    match &shape.geometry {
        ShapeGeometry::Polyline {
            points: line,
            closed,
            ghost,
        } => {
            out.push(0);
            points(out, line);
            out.push(u32::from(*closed));
            for g in ghost {
                match g {
                    None => out.push(0),
                    Some(p) => out.extend([1, p.x.raw() as u32, p.y.raw() as u32]),
                }
            }
        }
        ShapeGeometry::Filled { outer, holes } => {
            out.push(1);
            points(out, outer);
            out.push(holes.len() as u32);
            holes.iter().for_each(|hole| points(out, hole));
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

/// Whether the closed segment from `start` to `end` touches no opaque tile and no `OPAQUE`
/// shape; `world::line_of_sight` stays tiles only. The tile errors come first; a segment the
/// shape layer refuses as too long is `RayLimit`, and any other shape error `OutOfRange`.
pub fn line_of_sight_with_shapes(
    map: &crate::TileMap,
    layer: &ShapeLayer,
    start: WorldPos,
    end: WorldPos,
) -> Result<bool, crate::QueryError> {
    if !crate::line_of_sight(map, start, end)? {
        return Ok(false);
    }
    layer
        .line_of_sight(start, end)
        .map_err(|error| match error {
            ShapeError::QueryLimit => crate::QueryError::RayLimit,
            _ => crate::QueryError::OutOfRange,
        })
}
