//! Pre-start `Ping`/`Pong` exchange, integer RTT medians, and joiner `Ready` emission (rules 18, 21).

use crate::PeerId;
use crate::control::ControlMessage;
use crate::peer::{
    Dest, HANDSHAKE_PING_INTERVAL_MS, JoinRole, Peer, READY_DEFAULT_RTT_MS, READY_PING_SAMPLES,
    READY_PING_TIMEOUT_MS, RTT_WINDOW, Role,
};
use crate::wire::Datagram;
use game::Game;
use std::collections::{BTreeMap, VecDeque};

pub(crate) struct PingState {
    pub(crate) next_stamp: u32,
    pub(crate) start_ms: Option<u64>,
    pub(crate) last_ping_ms: Option<u64>,
    pub(crate) sent: BTreeMap<(PeerId, u32), u64>,
    pub(crate) samples: BTreeMap<PeerId, VecDeque<u32>>,
    pub(crate) join_role: Option<JoinRole>,
    pub(crate) ready_sent: bool,
}

impl PingState {
    pub(crate) fn new(join_role: Option<JoinRole>) -> Self {
        Self {
            next_stamp: 1,
            start_ms: None,
            last_ping_ms: None,
            sent: BTreeMap::new(),
            samples: BTreeMap::new(),
            join_role,
            ready_sent: false,
        }
    }
}

/// Integer median of a non-empty RTT sample window (rule 21, float-free).
pub(crate) fn median_rtt(samples: &VecDeque<u32>) -> Option<u32> {
    if samples.is_empty() {
        return None;
    }
    let mut sorted: Vec<u32> = samples.iter().copied().collect();
    sorted.sort_unstable();
    let mid = sorted.len() / 2;
    if sorted.len() % 2 == 1 {
        Some(sorted[mid])
    } else {
        Some(((u64::from(sorted[mid - 1]) + u64::from(sorted[mid])) / 2) as u32)
    }
}

impl<G: Game> Peer<G> {
    pub(crate) fn record_rtt(&mut self, peer: PeerId, rtt_ms: u32) {
        self.ensure_link(peer, Role::Watcher);
        let win = self.pings.samples.entry(peer).or_default();
        if win.len() >= RTT_WINDOW {
            win.pop_front();
        }
        win.push_back(rtt_ms);
        if let Some(link) = self.status.links.get_mut(&peer) {
            link.rtt_ms = median_rtt(win);
        }
    }

    pub(crate) fn on_pong(&mut self, from: PeerId, stamp: u32, now_ms: u64) {
        if let Some(sent_ms) = self.pings.sent.remove(&(from, stamp)) {
            let rtt = now_ms.saturating_sub(sent_ms).min(u64::from(u32::MAX)) as u32;
            self.record_rtt(from, rtt);
        }
    }

    fn prestart_ping_targets(&self) -> Vec<PeerId> {
        let mut out = Vec::new();
        if let Some(hs) = &self.host_hs {
            for &(pid, slots) in &hs.initial_members {
                if pid != self.me && slots > 0 && !out.contains(&pid) {
                    out.push(pid);
                }
            }
        } else if self.pings.join_role == Some(JoinRole::Start) {
            for m in &self.room_members {
                if m.peer != self.me && m.slots > 0 && !out.contains(&m.peer) {
                    out.push(m.peer);
                }
            }
            if self.host_id != self.me && !out.contains(&self.host_id) {
                out.push(self.host_id);
            }
        }
        out
    }

    pub(crate) fn step_prestart_pings(&mut self, now_ms: u64) {
        if self.match_start.is_some() || self.outcome.is_some() {
            return;
        }
        if !self.is_host
            && (self.pings.join_role != Some(JoinRole::Start)
                || self.join_hs.as_ref().is_none_or(|j| j.welcome_fp.is_none()))
        {
            return;
        }
        let targets = self.prestart_ping_targets();
        let start_ms = *self.pings.start_ms.get_or_insert(now_ms);
        let due = self
            .pings
            .last_ping_ms
            .is_none_or(|last| now_ms.saturating_sub(last) >= HANDSHAKE_PING_INTERVAL_MS);
        if due && !targets.is_empty() {
            self.pings.last_ping_ms = Some(now_ms);
            self.pings
                .sent
                .retain(|_, &mut t| now_ms.saturating_sub(t) <= READY_PING_TIMEOUT_MS);
            for &peer in &targets {
                let stamp = self.pings.next_stamp;
                self.pings.next_stamp = self.pings.next_stamp.wrapping_add(1).max(1);
                self.pings.sent.insert((peer, stamp), now_ms);
                let _ = self.queue_datagram(Dest::Peer(peer), Datagram::Ping { stamp }, now_ms);
            }
        }
        if !self.is_host
            && !self.pings.ready_sent
            && let Some(fp) = self.join_hs.as_ref().and_then(|j| j.welcome_fp)
        {
            let have_all = targets.iter().all(|p| {
                self.pings
                    .samples
                    .get(p)
                    .is_some_and(|w| w.len() >= READY_PING_SAMPLES)
            });
            let timed_out = now_ms.saturating_sub(start_ms) >= READY_PING_TIMEOUT_MS;
            if have_all || timed_out {
                let rtt_ms: Vec<(PeerId, u32)> = targets
                    .iter()
                    .take(4)
                    .map(|&p| {
                        let med = self
                            .status
                            .links
                            .get(&p)
                            .and_then(|l| l.rtt_ms)
                            .unwrap_or(READY_DEFAULT_RTT_MS);
                        (p, med)
                    })
                    .collect();
                self.pings.ready_sent = true;
                self.send_control(
                    self.host_id,
                    &ControlMessage::Ready {
                        fingerprint: fp,
                        rtt_ms,
                    },
                );
            }
        }
    }
}
