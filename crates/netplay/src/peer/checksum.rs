//! Periodic confirmed checksums and `RecordDigest` comparison (rollback netcode rules 20, 22, 23).

use crate::control::ControlMessage;
use crate::desync::{DesyncReport, compare_record_digests, record_digest_blocks};
use crate::peer::Peer;
use crate::peer::desync_exchange::DesyncExchange;
use crate::{MatchStart, PeerId};
use fixed::StateHash;
use game::Game;
use std::collections::{BTreeMap, BTreeSet};

const MAX_PENDING_CHECKSUMS: usize = 1024;
const MAX_PENDING_CHECKSUMS_PER_PEER: usize = 256;

#[derive(Default)]
pub(crate) struct ChecksumState {
    next_send_tick: Option<u32>,
    remote: BTreeMap<(PeerId, u32), StateHash>,
    agreed_by: BTreeMap<u32, BTreeSet<PeerId>>,
    pub(crate) last_agreed: Option<u32>,
    digest_from: BTreeSet<PeerId>,
    pub(crate) exchange: Option<DesyncExchange>,
    pub(crate) report: Option<DesyncReport>,
}

impl<G: Game> Peer<G> {
    /// Highest checksum tick on which every slot owner agreed so far (rule 20, rule 24).
    pub fn last_agreed_checksum_tick(&self) -> Option<u32> {
        self.checksums.last_agreed
    }

    /// Sends this peer's `RecordDigest` over complete aligned blocks up to `end_tick` (rule 22).
    pub fn send_record_digest(&mut self, end_tick: Option<u32>) {
        let Some(ms) = self.match_start.clone() else {
            return;
        };
        if ms.roster.owned_mask(self.me) == 0 {
            return;
        }
        let Some(tl) = &self.timeline else {
            return;
        };
        let (start_tick, inputs, hashes) = tl.history();
        let blocks = record_digest_blocks(start_tick, inputs, hashes, end_tick, ms.checksum_every);
        let msg = ControlMessage::RecordDigest { blocks };
        for peer in self.other_slot_owners(&ms) {
            self.send_control(peer, &msg);
        }
    }

    pub(crate) fn on_checksum(&mut self, from: PeerId, tick: u32, hash: StateHash, now_ms: u64) {
        if self.outcome.is_some() || self.checksums.exchange.is_some() {
            return;
        }
        let Some(ms) = self.match_start.clone() else {
            return;
        };
        let step = u32::from(ms.checksum_every);
        if step == 0 || !tick.is_multiple_of(step) {
            self.count_hostile(from, now_ms);
            return;
        }
        if let Some(local_hash) = self
            .timeline
            .as_ref()
            .and_then(|tl| tl.confirmed_hash(tick))
        {
            self.apply_confirmed_checksum(&ms, from, tick, hash, local_hash, now_ms);
            return;
        }
        if self
            .timeline
            .as_ref()
            .is_some_and(|tl| tick < tl.history().0)
        {
            return;
        }
        if !self.checksums.remote.contains_key(&(from, tick)) {
            let peer_count = self
                .checksums
                .remote
                .range((from, 0)..=(from, u32::MAX))
                .count();
            if peer_count >= MAX_PENDING_CHECKSUMS_PER_PEER
                || self.checksums.remote.len() >= MAX_PENDING_CHECKSUMS
            {
                return;
            }
        }
        self.checksums.remote.insert((from, tick), hash);
        self.check_pending_checksums(now_ms);
    }

    pub(crate) fn on_record_digest(&mut self, from: PeerId, blocks: &[(u32, u64)], now_ms: u64) {
        if self.outcome.is_some() {
            return;
        }
        // Each member sends one digest at the agreed end; a repeat would rehash the whole history.
        if !self.checksums.digest_from.insert(from) {
            self.count_hostile(from, now_ms);
            return;
        }
        if blocks.is_empty() {
            return;
        }
        let Some(ms) = self.match_start.clone() else {
            return;
        };
        let Some(tl) = &self.timeline else {
            return;
        };
        let (start_tick, inputs, hashes) = tl.history();
        let local = record_digest_blocks(start_tick, inputs, hashes, None, ms.checksum_every);
        if let Some(diff_start) = compare_record_digests(&local, blocks) {
            let diff_end =
                diff_start.saturating_add(u32::from(ms.checksum_every).saturating_sub(1));
            self.begin_desync(
                diff_end,
                format!("record digest mismatch in block {diff_start}..={diff_end}"),
                now_ms,
                true,
            );
        }
    }

    pub(crate) fn step_checksums(&mut self, now_ms: u64) {
        if self.outcome.is_some() {
            return;
        }
        let Some(ms) = self.match_start.clone() else {
            return;
        };
        let step = u32::from(ms.checksum_every);
        let is_owner = ms.roster.owned_mask(self.me) != 0;
        let (start_tick, confirmed) = {
            let Some(tl) = &self.timeline else {
                return;
            };
            (tl.history().0, tl.confirmed())
        };
        if self.checksums.exchange.is_none()
            && let Some(c) = confirmed
        {
            let first = start_tick.div_ceil(step).saturating_mul(step);
            let mut next = *self.checksums.next_send_tick.get_or_insert(first);
            while next <= c {
                if is_owner
                    && let Some(hash) = self
                        .timeline
                        .as_ref()
                        .and_then(|tl| tl.confirmed_hash(next))
                {
                    let msg = ControlMessage::Checksum { tick: next, hash };
                    for peer in self.other_slot_owners(&ms) {
                        self.send_control(peer, &msg);
                    }
                }
                let Some(adv) = next.checked_add(step) else {
                    break;
                };
                next = adv;
            }
            self.checksums.next_send_tick = Some(next);
            self.check_pending_checksums(now_ms);
        }
        self.step_desync_exchange(&ms, now_ms);
    }

    fn check_pending_checksums(&mut self, now_ms: u64) {
        let Some(ms) = self.match_start.clone() else {
            return;
        };
        let Some(confirmed) = self.timeline.as_ref().and_then(|tl| tl.confirmed()) else {
            return;
        };
        let ready: Vec<(PeerId, u32, StateHash)> = self
            .checksums
            .remote
            .iter()
            .filter(|&(&(_, t), _)| t <= confirmed)
            .map(|(&(p, t), &h)| (p, t, h))
            .collect();
        for (peer, tick, remote_hash) in ready {
            self.checksums.remote.remove(&(peer, tick));
            let Some(local_hash) = self
                .timeline
                .as_ref()
                .and_then(|tl| tl.confirmed_hash(tick))
            else {
                continue;
            };
            if self.apply_confirmed_checksum(&ms, peer, tick, remote_hash, local_hash, now_ms) {
                return;
            }
        }
    }

    fn apply_confirmed_checksum(
        &mut self,
        ms: &MatchStart,
        peer: PeerId,
        tick: u32,
        remote_hash: StateHash,
        local_hash: StateHash,
        now_ms: u64,
    ) -> bool {
        if local_hash != remote_hash {
            self.begin_desync(
                tick,
                format!("checksum mismatch at tick {tick}"),
                now_ms,
                true,
            );
            return true;
        }
        if self.checksums.last_agreed.is_some_and(|la| tick <= la) {
            return false;
        }
        if self.checksums.agreed_by.len() >= MAX_PENDING_CHECKSUMS
            && !self.checksums.agreed_by.contains_key(&tick)
        {
            return false;
        }
        let other_owners = self.other_slot_owners(ms);
        let set = self.checksums.agreed_by.entry(tick).or_default();
        set.insert(peer);
        if other_owners.iter().all(|o| set.contains(o)) {
            self.checksums.last_agreed = Some(
                self.checksums
                    .last_agreed
                    .map_or(tick, |prev| prev.max(tick)),
            );
            self.checksums.agreed_by.retain(|&t, _| t > tick);
        }
        false
    }

    pub(crate) fn other_slot_owners(&self, ms: &MatchStart) -> Vec<PeerId> {
        ms.roster
            .slots
            .iter()
            .flatten()
            .copied()
            .filter(|&p| p != self.me)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }
}
