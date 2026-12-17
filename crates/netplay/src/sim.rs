//! Deterministic virtual-clock network simulator (rollback netcode rule 51).

pub mod link;

pub use link::{LinkModel, ScheduleEntry, SimEvent, schedule_digest};

use crate::PeerId;
use link::{DUPLICATE_OFFSET_US, REORDER_DELAY_US, SimRng};
use std::collections::{BTreeMap, BTreeSet};

struct InFlight {
    deliver_us: u64,
    seq: u64,
    from: PeerId,
    bytes: Vec<u8>,
}

/// Deterministic, integer-only network simulator with a virtual microsecond clock (rule 51).
pub struct SimNet {
    now_us: u64,
    next_seq: u64,
    rng: SimRng,
    default_model: LinkModel,
    link_models: BTreeMap<(PeerId, PeerId), LinkModel>,
    link_tx_end: BTreeMap<(PeerId, PeerId), u64>,
    endpoints: BTreeSet<PeerId>,
    inboxes: BTreeMap<PeerId, Vec<InFlight>>,
    events: Vec<SimEvent>,
    schedule: Vec<ScheduleEntry>,
}

impl SimNet {
    /// Creates an empty simulator at time 0 with the given RNG seed.
    pub fn new(seed: u64) -> Self {
        Self {
            now_us: 0,
            next_seq: 0,
            rng: SimRng::new(seed),
            default_model: LinkModel::default(),
            link_models: BTreeMap::new(),
            link_tx_end: BTreeMap::new(),
            endpoints: BTreeSet::new(),
            inboxes: BTreeMap::new(),
            events: Vec::new(),
            schedule: Vec::new(),
        }
    }

    /// Current virtual clock in microseconds.
    pub fn now_us(&self) -> u64 {
        self.now_us
    }

    /// Current virtual clock in integer milliseconds (derived from `now_us`).
    pub fn now_ms(&self) -> u64 {
        self.now_us / 1000
    }

    /// Advances the virtual clock by `delta_us` microseconds.
    pub fn advance_us(&mut self, delta_us: u64) {
        self.now_us = self.now_us.saturating_add(delta_us);
    }

    /// Advances the virtual clock by `delta_ms` milliseconds.
    pub fn advance_ms(&mut self, delta_ms: u64) {
        self.advance_us(delta_ms.saturating_mul(1000));
    }

    /// Advances the virtual clock to at least `target_us` (never moves backwards).
    pub fn advance_to_us(&mut self, target_us: u64) {
        self.now_us = self.now_us.max(target_us);
    }

    /// Sets the fallback [`LinkModel`] for directed links without an explicit override.
    pub fn set_default_model(&mut self, model: LinkModel) {
        self.default_model = model;
    }

    /// Sets the [`LinkModel`] for directed link `from -> to`.
    pub fn set_link_model(&mut self, from: PeerId, to: PeerId, model: LinkModel) {
        self.link_models.insert((from, to), model);
    }

    /// Registers an endpoint `peer` on the simulated network.
    pub fn add_endpoint(&mut self, peer: PeerId) {
        self.endpoints.insert(peer);
        self.inboxes.entry(peer).or_default();
    }

    /// Removes an endpoint `peer`, discarding any undelivered datagrams queued for it.
    pub fn remove_endpoint(&mut self, peer: PeerId) -> bool {
        self.inboxes.remove(&peer);
        self.endpoints.remove(&peer)
    }

    /// Whether `peer` is currently registered on the simulated network.
    pub fn has_endpoint(&self, peer: PeerId) -> bool {
        self.endpoints.contains(&peer)
    }

    /// All currently registered endpoints in ascending `PeerId` order.
    pub fn endpoints(&self) -> impl Iterator<Item = PeerId> + '_ {
        self.endpoints.iter().copied()
    }

    /// Appends a scripted [`SimEvent`].
    pub fn schedule_event(&mut self, event: SimEvent) {
        self.events.push(event);
    }

    /// Whether `peer` is currently frozen by a [`SimEvent::FreezePeer`].
    pub fn is_frozen(&self, peer: PeerId) -> bool {
        self.events.iter().any(|ev| {
            matches!(
                *ev,
                SimEvent::FreezePeer { peer: p, start_us, end_us }
                    if p == peer && self.now_us >= start_us && self.now_us < end_us
            )
        })
    }

    /// Sends one datagram from `from` to `to` through the directed link's impairment model.
    pub fn send(&mut self, from: PeerId, to: PeerId, bytes: Vec<u8>) -> bool {
        if !self.endpoints.contains(&from) || !self.endpoints.contains(&to) {
            return false;
        }
        let model = self
            .link_models
            .get(&(from, to))
            .copied()
            .unwrap_or(self.default_model);
        if bytes.len() > model.mtu {
            return false;
        }
        if self.is_blocked(from, to) {
            return true;
        }
        let send_us = self.now_us;
        let tx_end = if model.bandwidth_bytes_per_ms > 0 {
            let start = send_us.max(self.link_tx_end.get(&(from, to)).copied().unwrap_or(0));
            let dur = (bytes.len() as u64)
                .saturating_mul(1000)
                .div_ceil(u64::from(model.bandwidth_bytes_per_ms));
            let end = start.saturating_add(dur);
            self.link_tx_end.insert((from, to), end);
            end
        } else {
            send_us
        };
        if self.rng.hit_per_mille(model.loss_per_mille) {
            return true;
        }
        let lat_us = u64::from(model.latency_ms).saturating_mul(1000);
        let jitter_us = u64::from(model.jitter_ms).saturating_mul(1000);
        let delay_us = if jitter_us > 0 {
            let lo = lat_us.saturating_sub(jitter_us);
            let span = lat_us
                .saturating_add(jitter_us)
                .saturating_sub(lo)
                .saturating_add(1);
            lo.saturating_add(self.rng.next_u64() % span)
        } else {
            lat_us
        };
        let extra = if self.rng.hit_per_mille(model.reorder_per_mille) {
            REORDER_DELAY_US
        } else {
            0
        };
        let deliver_us = tx_end.saturating_add(delay_us).saturating_add(extra);
        let duplicate = self.rng.hit_per_mille(model.duplicate_per_mille);
        self.enqueue(from, to, send_us, deliver_us, bytes.clone());
        if duplicate {
            self.enqueue(
                from,
                to,
                send_us,
                deliver_us.saturating_add(DUPLICATE_OFFSET_US),
                bytes,
            );
        }
        true
    }

    /// Drains all datagrams queued for `to` with `deliver_us <= now_us` in deterministic arrival order.
    pub fn deliver(&mut self, to: PeerId, out: &mut Vec<(PeerId, Vec<u8>)>) {
        let Some(inbox) = self.inboxes.get_mut(&to) else {
            return;
        };
        let now = self.now_us;
        let (mut ready, remaining): (Vec<_>, Vec<_>) =
            inbox.drain(..).partition(|p| p.deliver_us <= now);
        *inbox = remaining;
        ready.sort_by_key(|p| (p.deliver_us, p.seq));
        out.extend(ready.into_iter().map(|p| (p.from, p.bytes)));
    }

    /// Recorded delivery schedule since creation (test 16).
    pub fn schedule(&self) -> &[ScheduleEntry] {
        &self.schedule
    }

    /// Deterministic FNV-1a 64 digest of [`SimNet::schedule`] (test 16).
    pub fn schedule_digest(&self) -> u64 {
        schedule_digest(&self.schedule)
    }

    fn enqueue(&mut self, from: PeerId, to: PeerId, send_us: u64, deliver_us: u64, bytes: Vec<u8>) {
        let seq = self.next_seq;
        self.next_seq = self.next_seq.saturating_add(1);
        self.schedule.push(ScheduleEntry {
            from,
            to,
            send_us,
            deliver_us,
            len: bytes.len(),
        });
        if let Some(inbox) = self.inboxes.get_mut(&to) {
            inbox.push(InFlight {
                deliver_us,
                seq,
                from,
                bytes,
            });
        }
    }

    fn is_blocked(&self, from: PeerId, to: PeerId) -> bool {
        let now = self.now_us;
        self.events.iter().any(|ev| match ev {
            SimEvent::LinkDown {
                from: f,
                to: t,
                start_us,
                end_us,
            } => *f == from && *t == to && now >= *start_us && now < *end_us,
            SimEvent::Partition {
                side_a,
                side_b,
                start_us,
                end_us,
            } => {
                now >= *start_us
                    && now < *end_us
                    && ((side_a.contains(&from) && side_b.contains(&to))
                        || (side_b.contains(&from) && side_a.contains(&to)))
            }
            SimEvent::FreezePeer { .. } => false,
        })
    }
}
