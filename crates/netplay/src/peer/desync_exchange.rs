//! `Desync` broadcast, state freeze, and `ReplayChunk` hash-window exchange (rules 23, 24).

use crate::control::ControlMessage;
use crate::desync::{DesyncReport, build_desync_report};
use crate::peer::{DESYNC_EXCHANGE_TIMEOUT_MS, MatchEnd, Peer};
use crate::{MatchStart, PeerId};
use fixed::StateHash;
use game::Game;
use std::collections::{BTreeMap, VecDeque};

pub(crate) struct DesyncExchange {
    pub(crate) desync_tick: u32,
    pub(crate) window_start: u32,
    pub(crate) reason: String,
    pub(crate) started_ms: u64,
    pub(crate) sent_local: bool,
    pub(crate) chunks: BTreeMap<PeerId, (u32, Vec<StateHash>)>,
}

impl<G: Game> Peer<G> {
    /// Desync report produced once a desync exchange finishes (rules 23, 24).
    pub fn desync_report(&self) -> Option<&DesyncReport> {
        self.checksums.report.as_ref()
    }

    pub(crate) fn on_desync_msg(&mut self, tick: u32, reason: String, now_ms: u64) {
        if self.outcome.is_some() {
            return;
        }
        self.begin_desync(tick, reason, now_ms, false);
    }

    pub(crate) fn on_replay_chunk(
        &mut self,
        from: PeerId,
        start_tick: u32,
        hashes: Vec<StateHash>,
        now_ms: u64,
    ) {
        if self.outcome.is_some() || hashes.is_empty() {
            return;
        }
        if self.checksums.exchange.is_none() {
            let end_tick = start_tick.saturating_add((hashes.len() - 1) as u32);
            self.begin_desync(end_tick, "remote desync report".into(), now_ms, false);
        }
        if let Some(ex) = &mut self.checksums.exchange {
            ex.chunks.insert(from, (start_tick, hashes));
        }
    }

    pub(crate) fn begin_desync(&mut self, tick: u32, reason: String, now_ms: u64, detected: bool) {
        let Some(ms) = self.match_start.clone() else {
            return;
        };
        let is_owner = ms.roster.owned_mask(self.me) != 0;
        if !is_owner {
            // Rule 23: spectators stop and report locally and send nothing.
            let start = self.timeline.as_ref().map_or(0, |tl| tl.history().0);
            let win = self.compute_window_start(&ms, start, tick);
            let local = self.slice_local_hashes(win, tick);
            let partial = local.len() < (tick.saturating_sub(win) as usize + 1);
            let mut map = BTreeMap::new();
            map.insert(self.me, local);
            self.checksums.report = Some(build_desync_report(
                self.me,
                win,
                tick,
                reason.clone(),
                map,
                partial,
            ));
            self.outcome = Some(MatchEnd::Desync { tick, reason });
            return;
        }
        if self.checksums.exchange.is_none() {
            let start = self.timeline.as_ref().map_or(0, |tl| tl.history().0);
            let win = self.compute_window_start(&ms, start, tick);
            self.checksums.exchange = Some(DesyncExchange {
                desync_tick: tick,
                window_start: win,
                reason: reason.clone(),
                started_ms: now_ms,
                sent_local: false,
                chunks: BTreeMap::new(),
            });
            if detected {
                let msg = ControlMessage::Desync { tick, reason };
                for peer in self.other_slot_owners(&ms) {
                    self.send_control(peer, &msg);
                }
            }
        }
    }

    pub(crate) fn step_desync_exchange(&mut self, ms: &MatchStart, now_ms: u64) {
        let Some(ex) = self.checksums.exchange.as_ref() else {
            return;
        };
        let (desync_tick, win_start, started_ms, sent_local) = (
            ex.desync_tick,
            ex.window_start,
            ex.started_ms,
            ex.sent_local,
        );
        let confirmed = self.timeline.as_ref().and_then(|tl| tl.confirmed());
        if !sent_local && confirmed.is_some_and(|c| c >= desync_tick) {
            let local_hashes = self.slice_local_hashes(win_start, desync_tick);
            if !local_hashes.is_empty() {
                let msg = ControlMessage::ReplayChunk {
                    start_tick: win_start,
                    hashes: local_hashes.clone(),
                };
                for peer in self.other_slot_owners(ms) {
                    self.send_control(peer, &msg);
                }
            }
            if let Some(ex) = &mut self.checksums.exchange {
                ex.chunks.insert(self.me, (win_start, local_hashes));
                ex.sent_local = true;
            }
        }
        let owners = self.other_slot_owners(ms);
        let all_recv = self.checksums.exchange.as_ref().is_some_and(|ex| {
            ex.sent_local
                && ex.chunks.contains_key(&self.me)
                && owners.iter().all(|o| ex.chunks.contains_key(o))
        });
        let all_acked = owners.iter().all(|o| {
            self.pending_bulk.get(o).is_none_or(VecDeque::is_empty)
                && self
                    .channels
                    .get(o)
                    .is_none_or(|c| c.in_flight_bytes() == 0 && c.pending_count() == 0)
        });
        let timed_out = now_ms.saturating_sub(started_ms) >= DESYNC_EXCHANGE_TIMEOUT_MS;
        if (all_recv && all_acked) || timed_out {
            let mut ex = self.checksums.exchange.take().expect("checked present");
            if !ex.sent_local {
                let local = self.slice_local_hashes(win_start, desync_tick);
                ex.chunks.insert(self.me, (win_start, local));
            }
            let full_expected = (desync_tick.saturating_sub(win_start) as usize) + 1;
            let mut partial = !all_recv;
            let mut report_win_start = win_start;
            for &(st, ref list) in ex.chunks.values() {
                if st > win_start {
                    partial = true;
                    if st <= desync_tick && !list.is_empty() {
                        report_win_start = report_win_start.max(st);
                    }
                }
            }
            let aligned_len = (desync_tick.saturating_sub(report_win_start) as usize) + 1;
            let mut aligned = BTreeMap::new();
            for (peer, (st, list)) in ex.chunks {
                let slice: Vec<StateHash> = if st <= report_win_start {
                    let skip = (report_win_start - st) as usize;
                    list.get(skip..)
                        .unwrap_or(&[])
                        .iter()
                        .take(aligned_len)
                        .copied()
                        .collect()
                } else {
                    partial = true;
                    Vec::new()
                };
                if slice.len() < aligned_len || aligned_len < full_expected {
                    partial = true;
                }
                aligned.insert(peer, slice);
            }
            self.checksums.report = Some(build_desync_report(
                self.me,
                report_win_start,
                desync_tick,
                ex.reason.clone(),
                aligned,
                partial,
            ));
            self.outcome = Some(MatchEnd::Desync {
                tick: desync_tick,
                reason: ex.reason,
            });
        }
    }

    fn compute_window_start(&self, ms: &MatchStart, start_tick: u32, desync_tick: u32) -> u32 {
        let floor = desync_tick.saturating_sub(u32::from(ms.checksum_every));
        let agreed_before = self
            .checksums
            .last_agreed
            .filter(|&la| la < desync_tick)
            .unwrap_or(floor);
        agreed_before.max(floor).max(start_tick).min(desync_tick)
    }

    fn slice_local_hashes(&self, win_start: u32, desync_tick: u32) -> Vec<StateHash> {
        let Some(tl) = &self.timeline else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for t in win_start..=desync_tick {
            if let Some(h) = tl.confirmed_hash(t) {
                out.push(h);
            } else {
                break;
            }
        }
        out
    }
}
