//! The streaming adapter (shapes and maps contract, fixed rules 13 and 14): its config checks, the
//! chunk envelope and the parks it owns.

use crate::config::absolute_raw;
use crate::keyed::is_keyed;
use crate::*;
use game::{HashState, StateHasher};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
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
