//! Desync report data model and aligned `RecordDigest` block hashing (rollback netcode rules 22, 24).

use crate::PeerId;
use crate::wire::encode_merged_inputs;
use fixed::StateHash;
use game::Inputs;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeMap;

const FNV_OFFSET: u64 = 0xCBF2_9CE4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01B3;

/// Protocol-level desync report exchanged on desync and serialized to `desync.json` (rules 23, 24).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesyncReport {
    pub local_peer: PeerId,
    pub window_start: u32,
    pub desync_tick: u32,
    pub reason: String,
    pub first_differing_tick: Option<u32>,
    #[serde(with = "serde_hash_map")]
    pub hashes: BTreeMap<PeerId, Vec<StateHash>>,
    #[serde(default, with = "serde_opt_hash")]
    pub majority_hash: Option<StateHash>,
    pub partial: bool,
}

/// Builds a [`DesyncReport`] from each peer's hash list starting at `window_start`, naming the
/// earliest tick where any two peers disagree and the majority hash when three or more peers report (rule 24).
pub fn build_desync_report(
    local_peer: PeerId,
    window_start: u32,
    desync_tick: u32,
    reason: String,
    hashes: BTreeMap<PeerId, Vec<StateHash>>,
    partial: bool,
) -> DesyncReport {
    let max_len = hashes.values().map(Vec::len).max().unwrap_or(0);
    let mut first_diff = None;
    let mut majority_hash = None;
    for offset in 0..max_len {
        let mut counts: BTreeMap<(u32, u32), usize> = BTreeMap::new();
        for list in hashes.values() {
            if let Some(h) = list.get(offset) {
                *counts.entry((h.a, h.b)).or_insert(0) += 1;
            }
        }
        if counts.len() > 1 {
            first_diff = window_start.checked_add(offset as u32);
            if hashes.len() >= 3 {
                let mut best: Option<((u32, u32), usize)> = None;
                let mut tied = false;
                for (hash_key, count) in counts {
                    match best {
                        None => best = Some((hash_key, count)),
                        Some((_, bc)) if count > bc => {
                            best = Some((hash_key, count));
                            tied = false;
                        }
                        Some((_, bc)) if count == bc => tied = true,
                        _ => {}
                    }
                }
                if let Some(((a, b), count)) = best
                    && !tied
                    && count > 1
                {
                    majority_hash = Some(StateHash { a, b });
                }
            }
            break;
        }
    }
    DesyncReport {
        local_peer,
        window_start,
        desync_tick,
        reason,
        first_differing_tick: first_diff,
        hashes,
        majority_hash,
        partial,
    }
}

/// Computes FNV-1a 64 digests over every complete aligned block of `checksum_every` ticks within
/// `[start_tick, min(end_tick, start_tick + len - 1)]` (rule 22).
///
/// Each tick feeds its rule 26 merged-inputs wire encoding followed by its `StateHash` as `u64` little-endian.
pub fn record_digest_blocks(
    start_tick: u32,
    inputs: &[Inputs],
    hashes: &[StateHash],
    end_tick: Option<u32>,
    checksum_every: u16,
) -> Vec<(u32, u64)> {
    let step = u32::from(checksum_every);
    let len = inputs.len().min(hashes.len());
    if step == 0 || len == 0 {
        return Vec::new();
    }
    let held_end = start_tick.saturating_add((len - 1) as u32);
    let limit = end_tick.map_or(held_end, |e| e.min(held_end));
    if limit < start_tick {
        return Vec::new();
    }
    let first_block = start_tick.div_ceil(step).saturating_mul(step);
    let mut out = Vec::new();
    let mut scratch = Vec::with_capacity(64);
    let mut block_start = first_block;
    while let Some(block_end) = block_start.checked_add(step - 1) {
        if block_end > limit {
            break;
        }
        let mut h = FNV_OFFSET;
        for tick in block_start..=block_end {
            let idx = (tick - start_tick) as usize;
            scratch.clear();
            let _ = encode_merged_inputs(&inputs[idx], &mut scratch);
            for &b in &scratch {
                h ^= u64::from(b);
                h = h.wrapping_mul(FNV_PRIME);
            }
            let hash_u64 = u64::from(hashes[idx].a) | (u64::from(hashes[idx].b) << 32);
            for b in hash_u64.to_le_bytes() {
                h ^= u64::from(b);
                h = h.wrapping_mul(FNV_PRIME);
            }
        }
        out.push((block_start, h));
        let Some(next) = block_start.checked_add(step) else {
            break;
        };
        block_start = next;
    }
    out
}

/// Compares shared aligned blocks between two `RecordDigest` lists, returning the first differing block start (rule 22).
pub fn compare_record_digests(local: &[(u32, u64)], remote: &[(u32, u64)]) -> Option<u32> {
    let map: BTreeMap<u32, u64> = local.iter().copied().collect();
    let mut diff: Option<u32> = None;
    for &(start, digest) in remote {
        if let Some(&mine) = map.get(&start)
            && mine != digest
        {
            diff = Some(diff.map_or(start, |prev| prev.min(start)));
        }
    }
    diff
}

mod serde_hash_map {
    use super::*;

    pub(super) fn serialize<S: Serializer>(
        map: &BTreeMap<PeerId, Vec<StateHash>>,
        s: S,
    ) -> Result<S::Ok, S::Error> {
        let hex_map: BTreeMap<PeerId, Vec<String>> = map
            .iter()
            .map(|(&p, list)| (p, list.iter().map(|h| h.to_hex()).collect()))
            .collect();
        hex_map.serialize(s)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        d: D,
    ) -> Result<BTreeMap<PeerId, Vec<StateHash>>, D::Error> {
        let hex_map = BTreeMap::<PeerId, Vec<String>>::deserialize(d)?;
        let mut out = BTreeMap::new();
        for (p, list) in hex_map {
            let mut hashes = Vec::with_capacity(list.len());
            for hex in list {
                let h = StateHash::from_hex(&hex)
                    .ok_or_else(|| serde::de::Error::custom("StateHash must be 16 hex digits"))?;
                hashes.push(h);
            }
            out.insert(p, hashes);
        }
        Ok(out)
    }
}

mod serde_opt_hash {
    use super::*;

    pub(super) fn serialize<S: Serializer>(h: &Option<StateHash>, s: S) -> Result<S::Ok, S::Error> {
        h.map(|v| v.to_hex()).serialize(s)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        d: D,
    ) -> Result<Option<StateHash>, D::Error> {
        let opt = Option::<String>::deserialize(d)?;
        match opt {
            None => Ok(None),
            Some(hex) => StateHash::from_hex(&hex)
                .map(Some)
                .ok_or_else(|| serde::de::Error::custom("StateHash must be 16 hex digits")),
        }
    }
}
