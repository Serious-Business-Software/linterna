use std::cmp::Reverse;
use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BinaryHeap};
use std::sync::Arc;

use crate::path::open_neighbors;
use crate::{TileCoord, TileMap};

/// A half-open tile rectangle with an inclusive minimum and `[width, height]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TileRect {
    pub min: TileCoord,
    pub size: [u32; 2],
}

impl TileRect {
    pub(crate) fn contains(self, at: TileCoord) -> bool {
        at.x >= self.min.x
            && at.y >= self.min.y
            && self.min.x.abs_diff(at.x) < self.size[0]
            && self.min.y.abs_diff(at.y) < self.size[1]
    }
}

/// The largest cost of a single open step, which bounds the span of the bucket queue.
const MAX_STEP: u32 = 14;
/// One bucket per possible step cost, so the circular queue never aliases a pending entry.
const SPAN: usize = MAX_STEP as usize + 1;
/// The cost stored for a tile the field never reached.
const UNREACHED: u32 = u32::MAX;
/// Areas with more cells than this are searched sparsely, so an extreme rectangle cannot
/// force a huge allocation.
const MAX_DENSE_CELLS: u64 = 1 << 20;

/// A distance field over the tiles of one rectangle.
#[derive(Clone, Debug)]
pub struct DistanceField {
    origin: TileCoord,
    size: [u32; 2],
    tiles: FieldTiles,
    reached: usize,
}

#[derive(Clone, Debug)]
enum FieldTiles {
    Dense(Vec<FieldTile>),
    Sparse(BTreeMap<TileCoord, FieldTile>),
}

#[derive(Clone, Copy, Debug)]
struct FieldTile {
    cost: u32,
    next: Option<TileCoord>,
}

impl DistanceField {
    /// Returns the shortest cost to any target for a tile reached by the field.
    pub fn cost(&self, at: TileCoord) -> Option<u32> {
        match &self.tiles {
            FieldTiles::Dense(tiles) => self
                .index(at)
                .map(|i| tiles[i].cost)
                .filter(|&cost| cost != UNREACHED),
            FieldTiles::Sparse(tiles) => tiles.get(&at).map(|tile| tile.cost),
        }
    }

    /// Chooses the legal neighbor on a shortest route: the lowest neighbor cost plus step cost. Ties
    /// prefer lower `x`, then lower `y`. Targets and unreached tiles return `None`.
    pub fn next_step(&self, at: TileCoord) -> Option<TileCoord> {
        match &self.tiles {
            FieldTiles::Dense(tiles) => self.index(at).and_then(|i| tiles[i].next),
            FieldTiles::Sparse(tiles) => tiles.get(&at).and_then(|tile| tile.next),
        }
    }

    /// Returns the cost and next step for `at` in one lookup, or `None` for an unreached tile.
    pub fn cost_and_step(&self, at: TileCoord) -> Option<(u32, Option<TileCoord>)> {
        match &self.tiles {
            FieldTiles::Dense(tiles) => self.index(at).and_then(|index| {
                let tile = &tiles[index];
                (tile.cost != UNREACHED).then_some((tile.cost, tile.next))
            }),
            FieldTiles::Sparse(tiles) => tiles.get(&at).map(|tile| (tile.cost, tile.next)),
        }
    }

    /// Returns how many tiles the field reached, which is the number of tiles with a cost.
    pub fn reached(&self) -> usize {
        self.reached
    }

    fn index(&self, at: TileCoord) -> Option<usize> {
        tile_index(self.origin, self.size, at)
    }
}

fn tile_index(origin: TileCoord, size: [u32; 2], at: TileCoord) -> Option<usize> {
    if at.x < origin.x || at.y < origin.y {
        return None;
    }
    let x = at.x.abs_diff(origin.x);
    let y = at.y.abs_diff(origin.y);
    (x < size[0] && y < size[1]).then(|| y as usize * size[0] as usize + x as usize)
}

/// What a solidity snapshot was built from, so the scratch can tell when it is stale.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SnapshotKey {
    seed: u32,
    generator: u32,
    revision: u64,
    origin: TileCoord,
    size: [u32; 2],
}

/// Reusable storage for repeated distance-field builds, so the bucket queue and the
/// solidity snapshot are not allocated again for every field.
#[derive(Clone, Debug, Default)]
pub struct DistanceScratch {
    buckets: Vec<Vec<TileCoord>>,
    solid: Vec<u8>,
    snapshot: Option<SnapshotKey>,
}

/// How many ticks an unused field stays in the cache.
pub const FIELD_RETENTION_TICKS: u64 = 64;
/// The most fields a cache keeps, bounding its memory.
pub const MAX_CACHED_FIELDS: usize = 16;

/// A bounded cache of distance fields keyed by their target tile. Fields do not
/// change while the map does not, so the cache keeps them across ticks until they
/// are evicted or the caller invalidates it.
#[derive(Clone, Debug, Default)]
pub struct DistanceFieldCache {
    fields: BTreeMap<TileCoord, CachedField>,
    scratch: DistanceScratch,
    clock: u64,
    built: u64,
}

#[derive(Clone, Debug)]
struct CachedField {
    field: Arc<DistanceField>,
    used_at: u64,
}

impl DistanceFieldCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the field for `target`, building it on first use, and marks it used this
    /// tick. The caller must call `invalidate` whenever the map changes.
    pub fn field(&mut self, map: &TileMap, area: TileRect, target: TileCoord) -> &DistanceField {
        let Self {
            fields,
            scratch,
            clock,
            built,
        } = self;
        let used_at = *clock;
        match fields.entry(target) {
            Entry::Occupied(entry) => {
                let cached = entry.into_mut();
                cached.used_at = used_at;
                cached.field.as_ref()
            }
            Entry::Vacant(entry) => {
                let field = Arc::new(distance_field_with(scratch, map, &[target], area, u32::MAX));
                *built = built.wrapping_add(1);
                entry.insert(CachedField { field, used_at }).field.as_ref()
            }
        }
    }

    /// Advances the cache one tick and drops fields that have gone unused for too long or
    /// that no longer fit under the limit.
    pub fn finish_tick(&mut self) {
        self.clock = self.clock.wrapping_add(1);
        let clock = self.clock;
        self.fields
            .retain(|_, cached| clock.wrapping_sub(cached.used_at) <= FIELD_RETENTION_TICKS);
        while self.fields.len() > MAX_CACHED_FIELDS {
            let oldest = self
                .fields
                .iter()
                .min_by_key(|(_, cached)| cached.used_at)
                .map(|(&at, _)| at);
            let Some(at) = oldest else { break };
            self.fields.remove(&at);
        }
    }

    /// Drops every field, which is required after the map changes.
    pub fn invalidate(&mut self) {
        self.fields.clear();
    }

    /// The number of fields currently cached.
    pub fn len(&self) -> usize {
        self.fields.len()
    }

    /// Whether the cache holds no fields.
    pub fn is_empty(&self) -> bool {
        self.fields.is_empty()
    }

    /// How many fields the cache has built since it was created.
    pub fn builds(&self) -> u64 {
        self.built
    }
}

/// Computes distances to open targets inside `area`, up to and including `max_cost`.
/// All steps stay within the rectangle and use the same movement rules as A*.
pub fn distance_field(
    map: &TileMap,
    targets: &[TileCoord],
    area: TileRect,
    max_cost: u32,
) -> DistanceField {
    distance_field_with(
        &mut DistanceScratch::default(),
        map,
        targets,
        area,
        max_cost,
    )
}

/// Computes a distance field using `scratch` for its bucket queue and solidity snapshot.
/// The returned field owns its tiles, so it stays valid when the scratch is used again.
pub fn distance_field_with(
    scratch: &mut DistanceScratch,
    map: &TileMap,
    targets: &[TileCoord],
    area: TileRect,
    max_cost: u32,
) -> DistanceField {
    let width = area.size[0] as usize;
    let cells = u64::from(area.size[0]) * u64::from(area.size[1]);
    if cells > MAX_DENSE_CELLS {
        return sparse_field(map, targets, area, max_cost);
    }
    let origin = area.min;
    let size = area.size;
    let mut field = DistanceField {
        origin,
        size,
        tiles: FieldTiles::Dense(vec![
            FieldTile {
                cost: UNREACHED,
                next: None,
            };
            cells as usize
        ]),
        reached: 0,
    };
    if cells == 0 {
        return field;
    }

    // One map lookup per cell, kept between builds until the map or the area changes.
    let key = SnapshotKey {
        seed: map.seed,
        generator: map.generator_id(),
        revision: map.revision(),
        origin,
        size,
    };
    if scratch.snapshot != Some(key) {
        scratch.solid.clear();
        scratch.solid.resize(cells as usize, 0);
        for y in 0..size[1] as usize {
            for x in 0..width {
                let at = TileCoord {
                    x: origin.x.wrapping_add(x as i32),
                    y: origin.y.wrapping_add(y as i32),
                };
                scratch.solid[y * width + x] = u8::from(map.get(at).solid);
            }
        }
        scratch.snapshot = Some(key);
    }
    let DistanceScratch { buckets, solid, .. } = scratch;
    let solid_at = |at: TileCoord| match tile_index(origin, size, at) {
        Some(index) => solid[index] != 0,
        None => true,
    };

    buckets.resize_with(SPAN, Vec::new);
    for bucket in buckets.iter_mut() {
        bucket.clear();
    }
    let mut pending = 0usize;
    for &target in targets {
        if !area.contains(target) || solid_at(target) {
            continue;
        }
        let index = tile_index(origin, size, target).expect("targets inside the area index");
        let FieldTiles::Dense(tiles) = &mut field.tiles else {
            unreachable!("a dense field was just built");
        };
        if tiles[index].cost == 0 {
            continue;
        }
        tiles[index].cost = 0;
        buckets[0].push(target);
        pending += 1;
    }

    // Dijkstra over a circular bucket queue: every pending cost stays within `MAX_STEP`
    // of the cursor, so one bucket per step is enough.
    let mut cursor = 0u32;
    while pending > 0 {
        let Some(at) = buckets[(cursor as usize) % SPAN].pop() else {
            cursor = cursor.saturating_add(1);
            continue;
        };
        pending -= 1;
        let index = tile_index(origin, size, at).expect("queued tiles are inside the area");
        let FieldTiles::Dense(tiles) = &mut field.tiles else {
            unreachable!("a dense field was just built");
        };
        let cost = tiles[index].cost;
        if cost != cursor {
            continue;
        }
        let column = at.x.abs_diff(origin.x) as usize;
        let row = at.y.abs_diff(origin.y) as usize;
        let mut best_step = None;
        for (dx, dy, step_cost) in STEPS {
            let (Some(nx), Some(ny)) = (at.x.checked_add(dx), at.y.checked_add(dy)) else {
                continue;
            };
            let Some(x) = inside(nx, origin.x, size[0]) else {
                continue;
            };
            let Some(y) = inside(ny, origin.y, size[1]) else {
                continue;
            };
            let next_index = y * width + x;
            if solid[next_index] != 0 {
                continue;
            }
            // A diagonal step needs both side tiles open, which are always inside the area.
            if dx != 0 && dy != 0 && (solid[row * width + x] != 0 || solid[y * width + column] != 0)
            {
                continue;
            }
            let next = TileCoord { x: nx, y: ny };
            let neighbor_cost = tiles[next_index].cost;
            // Lower-cost neighbors have already settled, so these costs are final.
            if neighbor_cost < cost {
                // Rank by the route through this neighbour, so every step stays on a shortest route.
                let candidate = (neighbor_cost + step_cost, next);
                best_step = Some(best_step.map_or(candidate, |best| candidate.min(best)));
                continue;
            }
            let Some(next_cost) = cost.checked_add(step_cost) else {
                continue;
            };
            if next_cost != UNREACHED && next_cost <= max_cost && next_cost < neighbor_cost {
                tiles[next_index] = FieldTile {
                    cost: next_cost,
                    next: None,
                };
                buckets[(next_cost as usize) % SPAN].push(next);
                pending += 1;
            }
        }
        tiles[index].next = best_step.map(|(_, next)| next);
    }
    if let FieldTiles::Dense(tiles) = &field.tiles {
        field.reached = tiles.iter().filter(|tile| tile.cost != UNREACHED).count();
    }
    field
}

/// The eight open steps, with the same costs as the shared path rules.
const STEPS: [(i32, i32, u32); 8] = [
    (-1, -1, 14),
    (-1, 0, 10),
    (-1, 1, 14),
    (0, -1, 10),
    (0, 1, 10),
    (1, -1, 14),
    (1, 0, 10),
    (1, 1, 14),
];

/// Returns the offset of `value` from `origin` when it is below `size`.
fn inside(value: i32, origin: i32, size: u32) -> Option<usize> {
    if value < origin {
        return None;
    }
    let offset = value.abs_diff(origin);
    (offset < size).then_some(offset as usize)
}

/// The sparse search for rectangles too large to store one tile per cell.
fn sparse_field(
    map: &TileMap,
    targets: &[TileCoord],
    area: TileRect,
    max_cost: u32,
) -> DistanceField {
    let mut tiles = BTreeMap::new();
    let mut frontier = BinaryHeap::new();
    for &target in targets {
        if area.contains(target) && !map.get(target).solid && !tiles.contains_key(&target) {
            tiles.insert(
                target,
                FieldTile {
                    cost: 0,
                    next: None,
                },
            );
            frontier.push(Reverse((0, target)));
        }
    }

    while let Some(Reverse((cost, at))) = frontier.pop() {
        if tiles[&at].cost != cost {
            continue;
        }
        let mut best_step = None;
        for (next, step_cost) in open_neighbors(map, at, |next| area.contains(next)) {
            let neighbor_cost = tiles.get(&next).map(|tile| tile.cost);
            if let Some(neighbor_cost) = neighbor_cost
                && neighbor_cost < cost
            {
                let candidate = (neighbor_cost + step_cost, next);
                best_step = Some(best_step.map_or(candidate, |best| candidate.min(best)));
                continue;
            }
            if let Some(next_cost) = cost.checked_add(step_cost)
                && next_cost <= max_cost
                && neighbor_cost.is_none_or(|known| next_cost < known)
            {
                tiles.insert(
                    next,
                    FieldTile {
                        cost: next_cost,
                        next: None,
                    },
                );
                frontier.push(Reverse((next_cost, next)));
            }
        }
        tiles.get_mut(&at).unwrap().next = best_step.map(|(_, next)| next);
    }
    DistanceField {
        origin: area.min,
        size: area.size,
        reached: tiles.len(),
        tiles: FieldTiles::Sparse(tiles),
    }
}
