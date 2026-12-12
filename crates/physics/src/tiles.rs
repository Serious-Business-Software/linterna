//! Fixed-point collision against a bounded tile occupancy.
//!
//! Tiles are unit squares whose lower-left corner is the integer grid coordinate times one world
//! unit. Every solid tile is an ordinary convex box, so contacts and casts share the convex
//! kernels. Occupancy is the sorted `solid` list inside a half-open `TileRect`; holes and
//! opaque-only tiles are not solid.

use crate::*;

/// A contact between a moving convex shape and one solid tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TileContact {
    /// The stable grid coordinate of the solid tile.
    pub tile: TileCoord,
    /// Contact whose normal points from the tile toward the moving shape.
    pub contact: Contact,
}

/// A cast hit against one solid tile. The time is a fraction of the supplied displacement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TileCastHit {
    /// The stable grid coordinate of the tile that stopped the cast.
    pub tile: TileCoord,
    /// The convex cast result against that tile.
    pub hit: CastHit,
}

/// Casts `moving` along `delta` against the solid tiles.
///
/// The nearest hit wins; equal reported times pick the lower grid coordinate by x then y, so
/// neighboring tiles along a seam never depend on list order. A start inside a tile reports time
/// zero without a normal, and the endpoint and touching-start rules are the convex cast rules.
/// Only tiles in the swept bounding box, plus a one-tile skin, are tested.
pub fn cast_tiles(moving: &Convex, solid: &[TileCoord], delta: Vec2Fx) -> Option<TileCastHit> {
    cast_solid_range(moving, solid, delta, None)
}

/// Casts against the occupied tiles inside caller-supplied bounds.
pub fn cast_tile_map(
    moving: &Convex,
    bounds: TileRect,
    solid: &[TileCoord],
    delta: Vec2Fx,
) -> Option<TileCastHit> {
    cast_solid_range(moving, solid, delta, Some(bounds))
}

/// Casts against the occupied tiles inside `bounds`, keeping only accepted hits.
pub(crate) fn cast_tile_map_where(
    moving: &Convex,
    bounds: TileRect,
    solid: &[TileCoord],
    delta: Vec2Fx,
    accept: impl FnMut(TileCastHit) -> bool,
) -> Option<TileCastHit> {
    cast_solid_range_where(moving, solid, delta, Some(bounds), accept)
}

fn cast_solid_range(
    moving: &Convex,
    solid: &[TileCoord],
    delta: Vec2Fx,
    bounds: Option<TileRect>,
) -> Option<TileCastHit> {
    cast_solid_range_where(moving, solid, delta, bounds, |_| true)
}

fn cast_solid_range_where(
    moving: &Convex,
    solid: &[TileCoord],
    delta: Vec2Fx,
    bounds: Option<TileRect>,
    mut accept: impl FnMut(TileCastHit) -> bool,
) -> Option<TileCastHit> {
    let (start_min, start_max) = moving.bounds();
    let (end_min, end_max) = moving.translate(delta).bounds();
    let min = Vec2Fx::new(start_min.x.min(end_min.x), start_min.y.min(end_min.y));
    let max = Vec2Fx::new(start_max.x.max(end_max.x), start_max.y.max(end_max.y));
    let (first, last) = tile_query_range(min, max);
    let mut best: Option<TileCastHit> = None;
    for_each_solid_in(solid, first, last, |tile| {
        if bounds.is_some_and(|area| !tile_in_bounds(area, tile)) {
            return;
        }
        let Some(hit) = cast(moving, &tile_shape(tile), delta) else {
            return;
        };
        let candidate = TileCastHit { tile, hit };
        if !accept(candidate) {
            return;
        }
        let key = |value: &TileCastHit| (value.hit.toi, value.tile.x, value.tile.y);
        if best.is_none_or(|known| key(&candidate) < key(&known)) {
            best = Some(candidate);
        }
    });
    best
}

/// A convex view of one unit tile in the origin-relative frame.
pub fn tile_shape(at: TileCoord) -> Convex {
    let half = Fx(Fx::ONE.raw() / 2);
    place_shape(
        &ConvexShape::Box {
            half_extents: Vec2Fx::new(half, half),
        },
        tile_center(at),
        Angle(0),
        LocalPose::default(),
    )
}

/// Lower-left corner of a tile in the origin-relative frame.
pub fn tile_origin(at: TileCoord) -> Vec2Fx {
    let raw = |v: i32| Fx(v.wrapping_mul(Fx::ONE.raw()));
    Vec2Fx::new(raw(at.x), raw(at.y))
}

/// Center of a tile in the origin-relative frame.
pub fn tile_center(at: TileCoord) -> Vec2Fx {
    let raw = |v: i32| {
        Fx(v.wrapping_mul(Fx::ONE.raw())
            .wrapping_add(Fx::ONE.raw() / 2))
    };
    Vec2Fx::new(raw(at.x), raw(at.y))
}

/// Half-open bounds of a tile in the origin-relative frame.
pub fn tile_bounds(at: TileCoord) -> (Vec2Fx, Vec2Fx) {
    let origin = tile_origin(at);
    (origin, origin.add(Vec2Fx::new(Fx::ONE, Fx::ONE)))
}

/// Whether a contact face points into another solid cell of the same map.
///
/// Adjacent cells are one continuous surface, so a face shared by two solid cells is not a
/// boundary the solver should push against. Callers drop these internal contacts to avoid
/// snagging on seams between tiles.
pub(crate) fn tile_face_is_internal(solid: &[TileCoord], tile: TileCoord, normal: Vec2Fx) -> bool {
    let occupied = |dx: i32, dy: i32| {
        tile.x
            .checked_add(dx)
            .zip(tile.y.checked_add(dy))
            .is_some_and(|(x, y)| solid.binary_search(&TileCoord { x, y }).is_ok())
    };
    (normal.x > Fx::ZERO && occupied(1, 0))
        || (normal.x < Fx::ZERO && occupied(-1, 0))
        || (normal.y > Fx::ZERO && occupied(0, 1))
        || (normal.y < Fx::ZERO && occupied(0, -1))
}

/// Whether a face of tile map `id` is internal (shapes and maps contract, fixed rule 7): the
/// neighbor cell is solid in the same map or, for a map on a keyed body only, in another
/// non-sensor tile map on that body with an equal filter and material. Streamed chunks all hang
/// on `STREAM_BODY`, so a body crossing a chunk border never snags; game bodies keep the old rule.
pub(crate) fn seam_is_internal(
    state: &CommandState,
    id: ColliderId,
    tile: TileCoord,
    normal: Vec2Fx,
) -> bool {
    let internal = |def: &ColliderDef| match &def.shape {
        ColliderShape::TileMap { solid, .. } => tile_face_is_internal(solid, tile, normal),
        _ => false,
    };
    let Some(def) = state.collider(id) else {
        return false;
    };
    internal(def)
        || crate::keyed::is_keyed(def.body.0)
            && state.colliders.iter().any(|(&other, sibling)| {
                other != id
                    && sibling.body == def.body
                    && sibling.filter == def.filter
                    && sibling.material == def.material
                    && sibling.kind != ColliderKind::Sensor
                    && internal(sibling)
            })
}

/// The collider whose contacts a tile map's contacts join (fixed rule 7): for a non-sensor map on a
/// keyed body, the lowest ID among that body's non-sensor tile maps with an equal filter and
/// material, so a box straddling two streamed chunks gets one contact surface, as on one map;
/// any other map is its own surface.
pub(crate) fn seam_surface(state: &CommandState, id: ColliderId) -> ColliderId {
    let Some(def) = state.collider(id) else {
        return id;
    };
    if !crate::keyed::is_keyed(def.body.0) || def.kind == ColliderKind::Sensor {
        return id;
    }
    let sibling = |sibling: &ColliderDef| {
        sibling.body == def.body
            && sibling.filter == def.filter
            && sibling.material == def.material
            && sibling.kind != ColliderKind::Sensor
            && matches!(sibling.shape, ColliderShape::TileMap { .. })
    };
    (state.colliders.iter())
        .find(|(_, other)| sibling(other))
        .map_or(id, |(&other, _)| other.min(id))
}

/// Whether a tile lies inside `bounds`. Negative coordinates use Euclidean offsets.
pub fn tile_in_bounds(bounds: TileRect, at: TileCoord) -> bool {
    let dx = i64::from(at.x) - i64::from(bounds.min.x);
    let dy = i64::from(at.y) - i64::from(bounds.min.y);
    (0..i64::from(bounds.size[0])).contains(&dx) && (0..i64::from(bounds.size[1])).contains(&dy)
}

fn clamp_coord(value: i64) -> i32 {
    match i32::try_from(value) {
        Ok(coord) => coord,
        Err(_) if value < 0 => i32::MIN,
        Err(_) => i32::MAX,
    }
}

/// Inclusive cell range that can touch a box, with a one-tile skin on each side.
fn tile_query_range(min: Vec2Fx, max: Vec2Fx) -> (TileCoord, TileCoord) {
    let unit = i64::from(Fx::ONE.raw());
    let low = |value: Fx| clamp_coord((i64::from(value.raw()) - unit).div_euclid(unit));
    let high = |value: Fx| clamp_coord((i64::from(value.raw()) + unit).div_euclid(unit));
    (
        TileCoord {
            x: low(min.x),
            y: low(min.y),
        },
        TileCoord {
            x: high(max.x),
            y: high(max.y),
        },
    )
}

/// The largest solid list that is cheaper to scan whole than to range-search.
const LINEAR_TILE_SCAN: usize = 64;

/// Visits the solid tiles that can affect an inclusive cell range.
///
/// Small lists are scanned whole. Larger occupancy is the canonical ascending `TileCoord` list:
/// rows are found with binary search when there are fewer rows than solid entries, and otherwise
/// the entries in the x range are scanned once with a y filter.
fn for_each_solid_in(
    solid: &[TileCoord],
    min: TileCoord,
    max: TileCoord,
    mut visit: impl FnMut(TileCoord),
) {
    if min.x > max.x || min.y > max.y {
        return;
    }
    if solid.len() <= LINEAR_TILE_SCAN {
        for &at in solid {
            visit(at);
        }
        return;
    }
    let first = solid.partition_point(|at| at.x < min.x);
    let end = solid.partition_point(|at| at.x <= max.x);
    let rows = &solid[first..end];
    let width = i64::from(max.x) - i64::from(min.x) + 1;
    if width <= rows.len() as i64 / 8 {
        let mut x = min.x;
        loop {
            let low = rows.partition_point(|at| (at.x, at.y) < (x, min.y));
            let high = rows.partition_point(|at| (at.x, at.y) <= (x, max.y));
            for &at in &rows[low..high] {
                visit(at);
            }
            if x == max.x {
                break;
            }
            x += 1;
        }
    } else {
        for &at in rows {
            if at.y >= min.y && at.y <= max.y {
                visit(at);
            }
        }
    }
}

/// All contacts between `shape` and the solid tiles, ordered by tile coordinate.
pub fn tile_contacts(shape: &Convex, solid: &[TileCoord]) -> Vec<TileContact> {
    contact_solid_range(shape, solid, None)
}

/// Contacts against the solid cells inside `bounds`, ordered by tile coordinate.
pub fn tile_map_contacts(
    shape: &Convex,
    bounds: TileRect,
    solid: &[TileCoord],
) -> Vec<TileContact> {
    contact_solid_range(shape, solid, Some(bounds))
}

fn contact_solid_range(
    shape: &Convex,
    solid: &[TileCoord],
    bounds: Option<TileRect>,
) -> Vec<TileContact> {
    let (min, max) = shape.bounds();
    let (first, last) = tile_query_range(min, max);
    let mut contacts = Vec::new();
    for_each_solid_in(solid, first, last, |tile| {
        if bounds.is_some_and(|area| !tile_in_bounds(area, tile)) {
            return;
        }
        if let Some(contact) = contact(shape, &tile_shape(tile)) {
            contacts.push(TileContact { tile, contact });
        }
    });
    contacts.sort_unstable_by_key(|entry| (entry.tile.x, entry.tile.y));
    contacts
}

/// Whether `shape` overlaps any solid tile with positive area.
pub fn tile_overlaps_solid(shape: &Convex, solid: &[TileCoord]) -> bool {
    tile_contacts(shape, solid)
        .iter()
        .any(|entry| entry.contact.depth > Fx::ZERO)
}

/// Whether `shape` overlaps any solid cell inside `bounds` with positive area.
pub fn tile_map_overlaps(shape: &Convex, bounds: TileRect, solid: &[TileCoord]) -> bool {
    tile_map_contacts(shape, bounds, solid)
        .iter()
        .any(|entry| entry.contact.depth > Fx::ZERO)
}

/// A borrowed bounded tile occupancy, the collision view of `ColliderShape::TileMap`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TileMapCollider<'a> {
    pub bounds: TileRect,
    pub solid: &'a [TileCoord],
}

impl<'a> TileMapCollider<'a> {
    pub const fn new(bounds: TileRect, solid: &'a [TileCoord]) -> Self {
        Self { bounds, solid }
    }

    /// Borrows the occupancy of a tile map collider shape.
    pub fn from_shape(shape: &'a ColliderShape) -> Option<Self> {
        match shape {
            ColliderShape::TileMap { bounds, solid } => Some(Self::new(*bounds, solid)),
            _ => None,
        }
    }

    pub fn contains(self, at: TileCoord) -> bool {
        tile_in_bounds(self.bounds, at)
    }

    /// Contacts against the occupied tiles inside these bounds.
    pub fn contacts(self, shape: &Convex) -> Vec<TileContact> {
        tile_map_contacts(shape, self.bounds, self.solid)
    }

    /// The deepest contact, with the lowest tile coordinate breaking ties.
    pub fn contact(self, shape: &Convex) -> Option<TileContact> {
        self.contacts(shape).into_iter().max_by(|a, b| {
            a.contact
                .depth
                .cmp(&b.contact.depth)
                .then_with(|| (b.tile.x, b.tile.y).cmp(&(a.tile.x, a.tile.y)))
        })
    }

    /// Casts against the occupied tiles inside these bounds.
    pub fn cast(self, moving: &Convex, delta: Vec2Fx) -> Option<TileCastHit> {
        cast_tile_map(moving, self.bounds, self.solid, delta)
    }

    /// Whether the shape overlaps any occupied tile with positive area.
    pub fn overlaps(self, shape: &Convex) -> bool {
        tile_map_overlaps(shape, self.bounds, self.solid)
    }
}

/// Reads the solid tiles inside `bounds` from a world map, in ascending x then y order.
///
/// Opaque-only tiles stay out, and the bounds are a half-open `TileRect`, so the result is the
/// canonical occupancy list a tile map collider expects.
pub fn read_tile_map(map: &world::TileMap, bounds: TileRect) -> Vec<TileCoord> {
    let start = [i64::from(bounds.min.x), i64::from(bounds.min.y)];
    let end = [
        start[0] + i64::from(bounds.size[0]),
        start[1] + i64::from(bounds.size[1]),
    ];
    let mut solid = Vec::new();
    for x in start[0]..end[0] {
        let Ok(x) = i32::try_from(x) else {
            continue;
        };
        for y in start[1]..end[1] {
            let Ok(y) = i32::try_from(y) else {
                continue;
            };
            let at = TileCoord { x, y };
            if map.get(at).solid {
                solid.push(at);
            }
        }
    }
    solid
}

/// Builds a tile map collider shape from a bounded region of a world map.
pub fn tile_map_shape(map: &world::TileMap, bounds: TileRect) -> ColliderShape {
    ColliderShape::TileMap {
        bounds,
        solid: read_tile_map(map, bounds),
    }
}
