//! In-match RTT echoes, frame-advantage time sync, slowdowns, and 30-tick waiting status (rules 6, 19, 21, 47).

use crate::peer::{Peer, STALL_WAITING_TICKS};
use crate::wire::{InputsDatagram, MAX_ECHOES, PingEcho};
use crate::{MatchStart, PeerId};
use game::Game;
use std::collections::{BTreeMap, VecDeque};

/// Number of recent advantage samples averaged per remote peer (rule 19).
pub(crate) const ADVANTAGE_WINDOW: usize = 32;
/// Minimum ticks between one-tick time-sync slowdowns (rule 19).
pub(crate) const SLOWDOWN_INTERVAL_TICKS: u32 = 20;
const MAX_TRACKED_STAMPS: usize = 64;

#[derive(Default)]
pub(crate) struct TimeSync {
    next_stamp: u32,
    sent_stamps: BTreeMap<u32, u64>,
    last_echoed_stamp: BTreeMap<PeerId, u32>,
    last_recv_stamp: BTreeMap<PeerId, (u32, u64)>,
    adv_samples: BTreeMap<PeerId, VecDeque<i32>>,
    remote_adv: BTreeMap<PeerId, i16>,
    next_slowdown_tick: u32,
    stall_since_ms: Option<u64>,
    rerun_window: VecDeque<(u64, u32)>,
}

impl<G: Game> Peer<G> {
    /// Updates in-match RTT (via ping echoes) and frame advantage from an incoming `Inputs` datagram (rule 19).
    pub(crate) fn on_inputs_sync(&mut self, from: PeerId, msg: &InputsDatagram, now_ms: u64) {
        if msg.ping_stamp != 0 {
            self.sync
                .last_recv_stamp
                .insert(from, (msg.ping_stamp, now_ms));
        }
        for echo in &msg.echoes {
            if echo.peer == self.me
                && echo.stamp != 0
                && self.sync.last_echoed_stamp.get(&from).is_none_or(|&prev| {
                    echo.stamp != prev && echo.stamp.wrapping_sub(prev) < (u32::MAX / 2)
                })
                && let Some(&sent_ms) = self.sync.sent_stamps.get(&echo.stamp)
            {
                self.sync.last_echoed_stamp.insert(from, echo.stamp);
                let rtt = now_ms
                    .saturating_sub(sent_ms)
                    .saturating_sub(u64::from(echo.age_ms))
                    .min(u64::from(u32::MAX)) as u32;
                self.record_rtt(from, rtt);
            }
        }
        self.sync.remote_adv.insert(from, msg.advantage);

        let local_tick = self
            .timeline
            .as_ref()
            .map_or(0i64, |tl| i64::from(tl.current_tick()));
        let rtt_ms = u64::from(
            self.status
                .links
                .get(&from)
                .and_then(|l| l.rtt_ms)
                .unwrap_or(0),
        );
        let one_way_ticks = (rtt_ms.saturating_mul(u64::from(G::TICK_RATE)) / 2000) as i64;
        let est_remote = i64::from(msg.current_tick).saturating_add(one_way_ticks);
        let sample = local_tick
            .saturating_sub(est_remote)
            .clamp(i64::from(i16::MIN), i64::from(i16::MAX)) as i32;

        let win = self.sync.adv_samples.entry(from).or_default();
        if win.len() >= ADVANTAGE_WINDOW {
            win.pop_front();
        }
        win.push_back(sample);
        let sum: i64 = win.iter().map(|&v| i64::from(v)).sum();
        let avg = (sum / (win.len() as i64)) as i16;
        if let Some(link) = self.status.links.get_mut(&from) {
            link.advantage = avg;
        }
    }

    /// Produces `(ping_stamp, advantage, echoes)` for an outgoing `Inputs` datagram (rule 19).
    pub(crate) fn make_sync_fields(
        &mut self,
        other_players: &[PeerId],
        now_ms: u64,
    ) -> (u32, i16, Vec<PingEcho>) {
        self.sync.next_stamp = self.sync.next_stamp.wrapping_add(1).max(1);
        let stamp = self.sync.next_stamp;
        self.sync.sent_stamps.insert(stamp, now_ms);
        while self.sync.sent_stamps.len() > MAX_TRACKED_STAMPS {
            if let Some(&oldest) = self.sync.sent_stamps.keys().next() {
                self.sync.sent_stamps.remove(&oldest);
            }
        }
        let mut echoes = Vec::new();
        for (&peer, &(s, recv_ms)) in &self.sync.last_recv_stamp {
            if echoes.len() >= MAX_ECHOES {
                break;
            }
            if other_players.contains(&peer) {
                let age_ms = now_ms.saturating_sub(recv_ms).min(u64::from(u16::MAX)) as u16;
                echoes.push(PingEcho {
                    peer,
                    stamp: s,
                    age_ms,
                });
            }
        }
        let mut max_adv: Option<i16> = None;
        for &peer in other_players {
            if self.sync.adv_samples.contains_key(&peer)
                && let Some(link) = self.status.links.get(&peer)
            {
                max_adv = Some(max_adv.map_or(link.advantage, |m| m.max(link.advantage)));
            }
        }
        let advantage = max_adv.unwrap_or(0);
        (stamp, advantage, echoes)
    }

    /// Returns `true` if time sync should skip one tick this frame (signal > 1 tick, at most once every 20 ticks).
    pub(crate) fn check_slowdown(
        &mut self,
        ms: &MatchStart,
        current_tick: u32,
        due_ticks: u32,
    ) -> bool {
        if due_ticks == 0 || current_tick < self.sync.next_slowdown_tick {
            return false;
        }
        let mut max_signal = i32::MIN;
        for owner in ms.roster.slots.iter().flatten().copied() {
            if owner == self.me {
                continue;
            }
            if !self.sync.adv_samples.contains_key(&owner) {
                continue;
            }
            let my_adv = self
                .status
                .links
                .get(&owner)
                .map_or(0, |l| i32::from(l.advantage));
            let their_adv = self
                .sync
                .remote_adv
                .get(&owner)
                .copied()
                .map_or(0, i32::from);
            max_signal = max_signal.max(my_adv - their_adv);
        }
        if max_signal > 1 {
            self.sync.next_slowdown_tick = current_tick.saturating_add(SLOWDOWN_INTERVAL_TICKS);
            true
        } else {
            false
        }
    }

    /// Updates `waiting_for`, per-link `waiting` flags (rule 6), and `rerun_ticks_per_sec` (rule 47).
    pub(crate) fn update_waiting_and_reruns(
        &mut self,
        ms: &MatchStart,
        effective_due: u32,
        ran: u32,
        stalled: bool,
        reran: u32,
        now_ms: u64,
    ) {
        if reran > 0 {
            self.sync.rerun_window.push_back((now_ms, reran));
        }
        while self
            .sync
            .rerun_window
            .front()
            .is_some_and(|&(t, _)| now_ms.saturating_sub(t) >= 1000)
        {
            self.sync.rerun_window.pop_front();
        }
        self.status.rerun_ticks_per_sec = self.sync.rerun_window.iter().map(|&(_, r)| r).sum();

        let since = if stalled {
            if ran > 0 {
                self.sync.stall_since_ms = Some(now_ms);
                self.status.waiting_for.clear();
                for link in self.status.links.values_mut() {
                    link.waiting = false;
                }
            }
            *self.sync.stall_since_ms.get_or_insert(now_ms)
        } else if ran > 0 || effective_due > 0 {
            self.sync.stall_since_ms = None;
            self.status.waiting_for.clear();
            for link in self.status.links.values_mut() {
                link.waiting = false;
            }
            return;
        } else {
            let Some(s) = self.sync.stall_since_ms else {
                return;
            };
            s
        };
        let stalled_ms = now_ms.saturating_sub(since);
        let threshold_reached = stalled_ms.saturating_mul(u64::from(G::TICK_RATE))
            >= u64::from(STALL_WAITING_TICKS) * 1000;
        if !threshold_reached {
            return;
        }
        let next_unconfirmed = self
            .timeline
            .as_ref()
            .and_then(|tl| tl.confirmed())
            .map_or(0, |c| c.saturating_add(1));
        let present = ms.roster.present_at(next_unconfirmed);
        // Reuse the status buffer throughout the stall. A peer can own
        // multiple slots, and slot order need not match peer order.
        let waiting = &mut self.status.waiting_for;
        waiting.clear();
        for (slot, owner) in ms.roster.slots.iter().enumerate() {
            if let Some(peer) = *owner
                && peer != self.me
                && (present & (1 << slot)) != 0
                && self.inputs.recv_contiguous[slot].is_none_or(|c| c < next_unconfirmed)
            {
                waiting.push(peer);
            }
        }
        waiting.sort_unstable();
        waiting.dedup();
        for (&peer, link) in &mut self.status.links {
            link.waiting = waiting.contains(&peer);
        }
    }
}
