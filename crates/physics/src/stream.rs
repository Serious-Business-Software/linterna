//! The streaming adapter (shapes and maps contract, fixed rules 13 and 14): its config checks, the
//! chunk envelope, the parks it owns, and the simulated area that decides which groups to park.

use crate::config::absolute_raw;
use crate::keyed::is_keyed;
use crate::math::{rotate, sin_cos};
use crate::*;
use game::{HashState, StateHasher};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use world::shapes::{ChunkBounds, MAX_SEGMENT};
use world::stream::{MAX_RADIUS, Residency, StreamConfig};
use world::{CHUNK_SIZE, ChunkCoord};

/// Checkpoint bytes of one fully solid 16 by 16 chunk collider, as measured.
pub const CHUNK_CHECKPOINT_BYTES: u64 = 2_122;

const ONE: i64 = Fx::ONE.raw() as i64;
const CHUNK_RAW: i64 = CHUNK_SIZE as i64 * ONE;

/// The parks this adapter owns, saved and hashed (`STP1`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StreamState {
    pub parked: BTreeSet<BodyId>,
}

/// The `STP1` tag, the count, then each parked body ID ascending.
impl HashState for StreamState {
    fn hash(&self, h: &mut StateHasher) {
        h.write_u32(u32::from_le_bytes(*b"STP1"));
        h.write(&self.parked.len());
        self.parked.iter().for_each(|id| h.write(&id.0));
    }
}

/// Saved as the ascending list of parked body IDs.
impl Serialize for StreamState {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.parked.iter().map(|id| id.0))
    }
}

/// Loading refuses unsorted, repeated or keyed IDs, so every state has one saved form.
impl<'de> Deserialize<'de> for StreamState {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let ids = Vec::<u64>::deserialize(deserializer)?;
        if ids.windows(2).any(|w| w[0] >= w[1]) || ids.iter().any(|&id| is_keyed(id)) {
            return Err(serde::de::Error::custom("parked IDs must ascend, unkeyed"));
        }
        Ok(StreamState {
            parked: ids.into_iter().map(BodyId).collect(),
        })
    }
}

fn ceil_sqrt(n: u128) -> u128 {
    let root = n.isqrt();
    root + u128::from(root * root < n)
}

/// `REACH`: the smallest whole number of units `r` with `r^2 >= 8 E^2` for `E = max_shape_extent`,
/// the farthest a convex collider can reach from its body origin (363 for the defaults).
pub fn reach(config: &PhysicsConfig) -> u32 {
    let e = config.limits.max_shape_extent.raw().unsigned_abs() as u128;
    ceil_sqrt(8 * e * e).div_ceil(ONE as u128) as u32
}

/// The smallest `load` radius with `min_load * 16 >= REACH + max_motion + 16` (28 for the defaults).
pub fn min_load(config: &PhysicsConfig) -> u32 {
    let need =
        i64::from(reach(config)) * ONE + i64::from(config.limits.max_motion.raw()) + CHUNK_RAW;
    need.div_euclid(CHUNK_RAW) as u32 + u32::from(need.rem_euclid(CHUNK_RAW) != 0)
}

/// The scene envelope in whole tile chunks, inset by `MAX_SEGMENT` on every side.
pub fn stream_bounds(config: &PhysicsConfig) -> ChunkBounds {
    let origin = absolute_raw(config.origin.rebase());
    let inset = i64::from(config.limits.scene_extent.raw()) - i64::from(MAX_SEGMENT.raw());
    let chunk = |v: i64| v.clamp(i32::MIN.into(), i32::MAX.into()) as i32;
    let [lo, hi] = [-inset, inset].map(|d| origin.map(|o| o + d));
    let min = lo.map(|v| chunk(v.div_euclid(CHUNK_RAW) + i64::from(v.rem_euclid(CHUNK_RAW) != 0)));
    let end = hi.map(|v| chunk(v.div_euclid(CHUNK_RAW)));
    ChunkBounds {
        min: ChunkCoord {
            x: min[0],
            y: min[1],
        },
        end: ChunkCoord {
            x: end[0],
            y: end[1],
        },
    }
}

/// The residency config the adapter needs: `min_load` from the reach and motion margin, bounds
/// from [`stream_bounds`], and every check of fixed rule 14. Any failure is
/// `InvalidValue("stream config")`.
pub fn stream_config(
    config: &PhysicsConfig,
    max_focuses: u8,
    max_resident: u32,
) -> Result<StreamConfig, PhysicsError> {
    let invalid = PhysicsError::InvalidValue("stream config");
    let limits = &config.limits;
    let aligned = config
        .origin
        .local
        .iter()
        .all(|l| l.raw() % ONE as i32 == 0);
    let load = min_load(config);
    let side = 2 * u64::from(load) + 1;
    let ok = aligned
        && limits.max_shape_extent >= MAX_SEGMENT
        && load <= u32::from(MAX_RADIUS)
        && u64::from(max_resident) < u64::from(limits.max_colliders)
        && 2 * u64::from(max_resident) < u64::from(limits.max_commands)
        && side * side * CHUNK_CHECKPOINT_BYTES <= u64::from(limits.max_checkpoint_bytes);
    if !ok {
        return Err(invalid);
    }
    let stream = StreamConfig {
        max_focuses,
        max_resident,
        min_load: load as u8,
        bounds: Some(stream_bounds(config)),
    };
    Residency::new(stream).map_err(|_| invalid)?;
    Ok(stream)
}

/// A body's radius in whole units: the smallest `r` reaching every point of its colliders.
fn radius(topology: &CommandState, id: BodyId) -> u32 {
    let mut farthest = 0u32;
    for def in topology.colliders.values().filter(|def| def.body == id) {
        let (points, extra) = match &def.shape {
            ColliderShape::Convex(shape) => {
                let placed = place_shape(shape, Vec2Fx::ZERO, Angle(0), def.local_pose);
                (placed.core().to_vec(), placed.radius().raw())
            }
            ColliderShape::TileMap { bounds, .. } => {
                let [w, h] = bounds.size.map(|s| s as i64);
                let (x, y) = (i64::from(bounds.min.x), i64::from(bounds.min.y));
                let corners = [(x, y), (x + w, y), (x, y + h), (x + w, y + h)];
                let at = |v: i64| {
                    Fx(v.saturating_mul(ONE)
                        .clamp(i32::MIN.into(), i32::MAX.into()) as i32)
                };
                (corners.map(|(x, y)| Vec2Fx::new(at(x), at(y))).to_vec(), 0)
            }
            shape => {
                let (sin, cos) = sin_cos(def.local_pose.rotation);
                let offset = def.local_pose.offset;
                let parts = shape
                    .segment_parts()
                    .map(|p| p.0.to_vec())
                    .unwrap_or_default();
                (
                    parts
                        .iter()
                        .map(|&p| offset.add(rotate(p, sin, cos)))
                        .collect(),
                    0,
                )
            }
        };
        for p in points {
            let distance = ceil_sqrt(p.length_sq_raw() as u128) as i64 + i64::from(extra.max(0));
            farthest =
                farthest.max((distance.div_euclid(ONE) + i64::from(distance % ONE != 0)) as u32);
        }
    }
    farthest
}

/// Which groups the adapter parks and unparks this tick, before the game's commands run.
#[doc(hidden)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParkChanges {
    pub parks: Vec<BodyId>,
    pub unparks: Vec<BodyId>,
    pub state: StreamState,
}

/// Bodies a command names, read through the topology before and after the batch.
fn named(before: &CommandState, after: &CommandState, command: &PhysicsCommand) -> Vec<BodyId> {
    let owner = |id: &ColliderId| {
        let def = before.collider(*id).or_else(|| after.collider(*id));
        def.map(|def| def.body).into_iter().collect()
    };
    use PhysicsCommand::*;
    match command {
        InsertBody(id, _) | RemoveBody(id) | SetVelocity(id, _) | SetKinematicTarget(id, _) => {
            vec![*id]
        }
        Park(id) | Unpark(id) | ApplyImpulse { body: id, .. } => vec![*id],
        InsertCollider(_, def) => vec![def.body],
        RemoveCollider(id) | SetFilter(id, _) | EditTiles(id, _) => owner(id),
        MoveCharacter(request) => owner(&request.collider),
        InsertJoint(_, def) => def.bodies.to_vec(),
        RemoveJoint(id) => (before.joint(*id).map(|def| def.bodies.to_vec())).unwrap_or_default(),
    }
}

/// The simulated area of fixed rule 13 against the topology after the game's commands: groups by
/// joints and overlapping grown bounds, each parked or unparked whole, in ascending lowest ID.
#[doc(hidden)]
pub fn park_changes(
    world: &PhysicsWorld,
    game: &[PhysicsCommand],
    resident: &BTreeSet<ChunkCoord>,
    state: &StreamState,
    keep: &BTreeSet<BodyId>,
) -> Result<ParkChanges, PhysicsError> {
    let config = world.config();
    let before = world
        .topology()
        .ok_or(PhysicsError::InvalidValue("stream topology"))?;
    let after = before.stage(config, game)?.state;
    let named: BTreeSet<BodyId> = game.iter().flat_map(|c| named(before, &after, c)).collect();
    let mut state = StreamState {
        parked: (state.parked.iter())
            .filter(|id| after.is_parked(**id))
            .copied()
            .collect(),
    };
    let origin = absolute_raw(config.origin.rebase());
    let margin = i64::from(config.limits.max_motion.raw());
    let mut bodies = Vec::new();
    for (&id, def) in &after.bodies {
        if def.kind == BodyKind::Static || is_keyed(id.0) {
            continue;
        }
        let pose = world.body(id).map_or(def.pose, |body| body.pose);
        let center = config.relative_raw(pose.position)?;
        let half = i64::from(radius(&after, id)) * ONE + margin;
        let rigid = (after.colliders.values())
            .all(|c| c.body != id || matches!(c.shape, ColliderShape::Convex(_)));
        bodies.push((id, center.map(|c| [c - half, c + half]), !rigid));
    }
    let index: BTreeMap<BodyId, usize> = bodies.iter().enumerate().map(|(i, b)| (b.0, i)).collect();
    let mut parent: Vec<usize> = (0..bodies.len()).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    fn join(parent: &mut [usize], a: usize, b: usize) {
        let (a, b) = (root(parent, a), root(parent, b));
        parent[a.max(b)] = a.min(b);
    }
    for joint in after.joints.values() {
        if let (Some(&a), Some(&b)) = (index.get(&joint.bodies[0]), index.get(&joint.bodies[1])) {
            join(&mut parent, a, b);
        }
    }
    let mut order: Vec<usize> = (0..bodies.len()).collect();
    order.sort_unstable_by_key(|&i| (bodies[i].1[0][0], i));
    let mut active: Vec<usize> = Vec::new();
    for &i in &order {
        let [x, y] = bodies[i].1;
        active.retain(|&j| bodies[j].1[0][1] >= x[0]);
        for &j in &active {
            let other = bodies[j].1[1];
            if other[0] <= y[1] && y[0] <= other[1] {
                join(&mut parent, i, j);
            }
        }
        active.push(i);
    }
    let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for i in 0..bodies.len() {
        groups.entry(root(&mut parent, i)).or_default().push(i);
    }
    let chunk = |v: i64| {
        v.div_euclid(CHUNK_RAW)
            .clamp(i32::MIN.into(), i32::MAX.into()) as i32
    };
    let inside = |[x, y]: [[i64; 2]; 2]| {
        let [x, y] = [
            x.map(|v| chunk(v + origin[0])),
            y.map(|v| chunk(v + origin[1])),
        ];
        (x[0]..=x[1])
            .all(|cx| (y[0]..=y[1]).all(|cy| resident.contains(&ChunkCoord { x: cx, y: cy })))
    };
    let mut changes = ParkChanges::default();
    for members in groups.values() {
        let ids = || members.iter().map(|&i| bodies[i].0);
        let game_parked = ids().any(|id| after.is_parked(id) && !state.parked.contains(&id));
        if game_parked || ids().any(|id| named.contains(&id)) {
            continue;
        }
        let simulated = ids().any(|id| keep.contains(&id))
            || members.iter().any(|&i| bodies[i].2)
            || members.iter().all(|&i| inside(bodies[i].1));
        if simulated {
            for id in ids().filter(|id| state.parked.remove(id)) {
                changes.unparks.push(id);
            }
        } else {
            for id in ids().filter(|id| !after.is_parked(*id)) {
                state.parked.insert(id);
                changes.parks.push(id);
            }
        }
    }
    changes.state = state;
    Ok(changes)
}
