//! Fixed-point collision against a bounded tile occupancy.
//!
//! Tiles are unit squares whose lower-left corner is the integer grid coordinate times one world
//! unit. Every solid tile is an ordinary convex box, so contacts and casts share the convex
//! kernels. Occupancy is the sorted `solid` list inside a half-open `TileRect`; holes and
//! opaque-only tiles are not solid.

use crate::*;
use std::ops::Deref;

/// A contact between a moving convex shape and one solid tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TileContact {
    /// The stable grid coordinate of the solid tile.
    pub tile: TileCoord,
    /// Contact whose normal points from the tile toward the moving shape.
    pub contact: Contact,
}

impl Deref for TileContact {
    type Target = Contact;

    fn deref(&self) -> &Self::Target {
        &self.contact
    }
}

/// A cast hit against one solid tile. The time is a fraction of the supplied displacement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TileCastHit {
    /// The stable grid coordinate of the tile that stopped the cast.
    pub tile: TileCoord,
    /// The convex cast result against that tile.
    pub hit: CastHit,
}

/// Alias for [`TileCastHit`].
pub type TileHit = TileCastHit;

impl Deref for TileCastHit {
    type Target = CastHit;

    fn deref(&self) -> &Self::Target {
        &self.hit
    }
}

/// Casts `moving` along `delta` against the solid tiles.
///
/// The nearest hit wins; equal reported times pick the lower grid coordinate by x then y, so
/// neighboring tiles along a seam never depend on list order. A start inside a tile reports time
/// zero without a normal, and the endpoint and touching-start rules are the convex cast rules.
pub fn cast_tiles(moving: &Convex, solid: &[TileCoord], delta: Vec2Fx) -> Option<TileCastHit> {
    let mut best: Option<TileCastHit> = None;
    for &tile in solid {
        let Some(hit) = cast(moving, &tile_shape(tile), delta) else {
            continue;
        };
        let candidate = TileCastHit { tile, hit };
        let key = |value: &TileCastHit| (value.hit.toi, value.tile.x, value.tile.y);
        if best.is_none_or(|known| key(&candidate) < key(&known)) {
            best = Some(candidate);
        }
    }
    best
}

/// Alias for [`cast_tiles`].
pub fn tile_cast(moving: &Convex, solid: &[TileCoord], delta: Vec2Fx) -> Option<TileCastHit> {
    cast_tiles(moving, solid, delta)
}

/// Alias for [`cast_tile_map`].
pub fn tile_map_cast(
    moving: &Convex,
    bounds: TileRect,
    solid: &[TileCoord],
    delta: Vec2Fx,
) -> Option<TileCastHit> {
    cast_tile_map(moving, bounds, solid, delta)
}

/// Alias for [`cast_tile_map`].
pub fn cast_solid_tiles(
    moving: &Convex,
    bounds: TileRect,
    solid: &[TileCoord],
    delta: Vec2Fx,
) -> Option<TileCastHit> {
    cast_tile_map(moving, bounds, solid, delta)
}

/// Casts against the occupied tiles inside caller-supplied bounds.
pub fn cast_tile_map(
    moving: &Convex,
    bounds: TileRect,
    solid: &[TileCoord],
    delta: Vec2Fx,
) -> Option<TileCastHit> {
    let occupied: Vec<TileCoord> = solid
        .iter()
        .copied()
        .filter(|&at| tile_in_bounds(bounds, at))
        .collect();
    cast_tiles(moving, &occupied, delta)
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

/// Alias for [`tile_shape`], named for callers that think of the tile as a box.
pub fn tile_box(at: TileCoord) -> Convex {
    tile_shape(at)
}

/// Alias for [`tile_shape`], named for the convex kernel.
pub fn tile_convex(at: TileCoord) -> Convex {
    tile_shape(at)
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

/// Whether a tile lies inside `bounds`. Negative coordinates use Euclidean offsets.
pub fn tile_in_bounds(bounds: TileRect, at: TileCoord) -> bool {
    let dx = i64::from(at.x) - i64::from(bounds.min.x);
    let dy = i64::from(at.y) - i64::from(bounds.min.y);
    (0..i64::from(bounds.size[0])).contains(&dx) && (0..i64::from(bounds.size[1])).contains(&dy)
}

/// All contacts between `shape` and the solid tiles, ordered by tile coordinate.
pub fn tile_contacts(shape: &Convex, solid: &[TileCoord]) -> Vec<TileContact> {
    let mut contacts = Vec::new();
    for &tile in solid {
        if let Some(contact) = contact(shape, &tile_shape(tile)) {
            contacts.push(TileContact { tile, contact });
        }
    }
    contacts.sort_unstable_by_key(|entry| (entry.tile.x, entry.tile.y));
    contacts
}

/// Alias for [`tile_contacts`].
pub fn contacts_with_tiles(shape: &Convex, solid: &[TileCoord]) -> Vec<TileContact> {
    tile_contacts(shape, solid)
}

/// Contacts against the solid cells inside `bounds`, ordered by tile coordinate.
pub fn tile_map_contacts(
    shape: &Convex,
    bounds: TileRect,
    solid: &[TileCoord],
) -> Vec<TileContact> {
    let occupied: Vec<TileCoord> = solid
        .iter()
        .copied()
        .filter(|&at| tile_in_bounds(bounds, at))
        .collect();
    tile_contacts(shape, &occupied)
}

/// Alias for [`tile_map_contacts`].
pub fn contacts_in_tiles(
    shape: &Convex,
    bounds: TileRect,
    solid: &[TileCoord],
) -> Vec<TileContact> {
    tile_map_contacts(shape, bounds, solid)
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

/// Alias for [`tile_overlaps_solid`].
pub fn overlaps_solid_tiles(shape: &Convex, solid: &[TileCoord]) -> bool {
    tile_overlaps_solid(shape, solid)
}

/// A borrowed bounded tile occupancy, the collision view of `ColliderShape::TileMap`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TileMapCollider<'a> {
    pub bounds: TileRect,
    pub solid: &'a [TileCoord],
}

/// Alias for [`TileMapCollider`].
pub type TileMapView<'a> = TileMapCollider<'a>;

/// Alias for [`TileMapCollider`].
pub type TileCollider<'a> = TileMapCollider<'a>;

impl<'a> TileMapCollider<'a> {
    pub const fn new(bounds: TileRect, solid: &'a [TileCoord]) -> Self {
        Self { bounds, solid }
    }

    /// Borrows the occupancy of a tile map collider shape.
    pub fn from_shape(shape: &'a ColliderShape) -> Option<Self> {
        match shape {
            ColliderShape::TileMap { bounds, solid } => Some(Self::new(*bounds, solid)),
            ColliderShape::Convex(_) => None,
        }
    }

    pub fn contains(self, at: TileCoord) -> bool {
        tile_in_bounds(self.bounds, at)
    }

    /// Contacts against the occupied tiles inside these bounds.
    pub fn contacts(self, shape: &Convex) -> Vec<TileContact> {
        let solid: Vec<TileCoord> = self
            .solid
            .iter()
            .copied()
            .filter(|&at| self.contains(at))
            .collect();
        tile_contacts(shape, &solid)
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
        self.contacts(shape)
            .iter()
            .any(|entry| entry.contact.depth > Fx::ZERO)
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

/// Alias for [`tile_map_shape`].
pub fn tile_occupancy(map: &world::TileMap, bounds: TileRect) -> ColliderShape {
    tile_map_shape(map, bounds)
}
