//! What one run produced: integers and text only, so two records compare exactly.

use fixed::StateHash;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// One run's outcome (rule 11). Replays are not kept; a run is re-created from its seeds when needed (rule 19).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunRecord {
    pub candidate: u32,
    /// The profile's number, in the file's `profiles` key order.
    pub profile: u16,
    /// The run index (with the file's seed, it determines the seeds).
    pub run: u32,
    pub game_seed: u32,
    /// One per bot slot, in the file's `players` order.
    pub bot_seeds: Vec<u32>,
    /// The index of the stop that ended the run; the tick limit is the last index.
    pub stopped_by: u16,
    /// The tick index at which the stop matched.
    pub ticks: u32,
    #[serde(serialize_with = "hash_out", deserialize_with = "hash_in")]
    pub final_hash: StateHash,
    /// In the file's metric order (its `metrics` key order); `None` is "not reached" or "missing".
    pub metrics: Vec<Option<i64>>,
    /// Heat-map positions: the map's index and the raw Q16.16 world position, chunks folded in.
    pub positions: Vec<(u16, [i64; 2])>,
    /// The `Progress` metric's value at the stop, for difficulty curves.
    pub progress: Option<i64>,
}

pub(crate) fn hash_out<S: Serializer>(hash: &StateHash, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&hash.to_hex())
}

pub(crate) fn hash_in<'de, D: Deserializer<'de>>(d: D) -> Result<StateHash, D::Error> {
    let text = String::deserialize(d)?;
    StateHash::from_hex(&text)
        .ok_or_else(|| serde::de::Error::custom(format!("{text:?} is not 16 hex digits")))
}
