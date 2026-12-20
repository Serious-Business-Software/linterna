//! Per-tick input scheduling, player-group input exchange, acks, keep-alive, and conflict handling (rules 4, 11, 17, 36).

use crate::control::SenderKind;
use crate::peer::{Dest, JoinRole, KEEPALIVE_INTERVAL_MS, Peer, Role};
use crate::start::PROTOCOL_VERSION;
use crate::timeline::MAX_INPUT_AHEAD;
use crate::wire::{
    DatagramKind, Header, InputsDatagram, MAX_RUN_TICKS, SlotAck, SlotRun, encode_inputs_trimmed,
};
use crate::{Group, NetError, PeerId, SlotInput};
use game::Game;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(crate) struct InputExchange {
    initialized: bool,
    local_sent: [BTreeMap<u32, SlotInput>; 4],
    peer_acked: BTreeMap<(PeerId, u8), u32>,
    pub(crate) recv_contiguous: [Option<u32>; 4],
    recv_seen: [BTreeSet<u32>; 4],
    acks_dirty: bool,
    last_sent_ms: Option<u64>,
}

impl InputExchange {
    fn ensure_init(&mut self, start_tick: u32, delay: u8) {
        if !self.initialized {
            let base = start_tick.saturating_add(u32::from(delay)).checked_sub(1);
            self.recv_contiguous = [base; 4];
            self.initialized = true;
        }
    }

    fn note_received(&mut self, slot: usize, tick: u32) {
        if self.recv_contiguous[slot].is_some_and(|c| tick <= c) {
            return;
        }
        self.recv_seen[slot].insert(tick);
        let mut next = self.recv_contiguous[slot].map_or(0, |c| c.saturating_add(1));
        while self.recv_seen[slot].remove(&next) {
            self.recv_contiguous[slot] = Some(next);
            self.acks_dirty = true;
            let Some(n) = next.checked_add(1) else {
                break;
            };
            next = n;
        }
    }
}

impl<G: Game> Peer<G> {
    pub(crate) fn on_inputs(&mut self, from: PeerId, msg: InputsDatagram, now_ms: u64) {
        if self.outcome.is_some() {
            return;
        }
        let Some(ms) = self.match_start.clone() else {
            if matches!(
                self.pings.join_role,
                Some(JoinRole::Spectate | JoinRole::Join { .. })
            ) || matches!(
                self.sender_kind(from),
                SenderKind::Host | SenderKind::SlotOwner
            ) {
                return;
            }
            self.count_hostile(from, now_ms);
            return;
        };
        let local_mask = ms.roster.owned_mask(self.me);
        // Rule 36: a peer owning no slots ignores Inputs without counting them.
        if local_mask == 0 {
            return;
        }
        // Rule 36: only a current slot owner may send Inputs.
        if ms.roster.owned_mask(from) == 0 {
            self.count_hostile(from, now_ms);
            return;
        }
        let max_tick = self
            .timeline
            .as_ref()
            .map_or(0, |tl| tl.current_tick())
            .saturating_add(u32::from(ms.prediction))
            .saturating_add(MAX_INPUT_AHEAD);
        for run in &msg.runs {
            let slot = usize::from(run.slot);
            if ms.roster.slots.get(slot).copied().flatten() != Some(from) {
                self.count_hostile(from, now_ms);
                return;
            }
            if !run.inputs.is_empty() {
                let Some(last_tick) = run.first_tick.checked_add((run.inputs.len() - 1) as u32)
                else {
                    self.count_hostile(from, now_ms);
                    return;
                };
                if last_tick > max_tick {
                    self.count_hostile(from, now_ms);
                    return;
                }
            }
        }
        let start_tick = self.timeline.as_ref().map_or(0, |tl| tl.history().0);
        self.inputs.ensure_init(start_tick, ms.input_delay);
        self.ensure_link(from, Role::Player);
        self.on_inputs_sync(from, &msg, now_ms);
        if let Some(link) = self.status.links.get_mut(&from) {
            link.last_tick_heard = Some(
                link.last_tick_heard
                    .map_or(msg.current_tick, |prev| prev.max(msg.current_tick)),
            );
        }
        for ack in &msg.acks {
            if ack.peer == self.me && (local_mask & (1 << ack.slot)) != 0 {
                self.inputs
                    .peer_acked
                    .entry((from, ack.slot))
                    .and_modify(|prev| *prev = (*prev).max(ack.tick))
                    .or_insert(ack.tick);
            }
        }
        let acked = (0..4u8)
            .filter(|s| local_mask & (1 << s) != 0)
            .map(|s| self.inputs.peer_acked.get(&(from, s)).copied())
            .collect::<Option<Vec<u32>>>()
            .and_then(|ticks| ticks.into_iter().min());
        if let Some(link) = self.status.links.get_mut(&from) {
            link.acked_tick = acked;
        }
        for run in msg.runs {
            let slot = usize::from(run.slot);
            for (i, inp) in run.inputs.into_iter().enumerate() {
                let tick = run.first_tick + i as u32;
                let res = self
                    .timeline
                    .as_mut()
                    .expect("timeline exists when match_start exists")
                    .add_input(slot, tick, inp);
                match res {
                    Ok(()) => self.inputs.note_received(slot, tick),
                    Err(NetError::Conflict { slot, tick }) => {
                        self.begin_desync(
                            tick,
                            format!("conflicting input for slot {slot} at tick {tick}"),
                            now_ms,
                            true,
                        );
                        return;
                    }
                    Err(_) => {
                        self.count_hostile(from, now_ms);
                        return;
                    }
                }
            }
        }
    }

    pub(crate) fn step_match_inputs(
        &mut self,
        due_ticks: u32,
        now_ms: u64,
        sample: &mut dyn FnMut(&G::State) -> Vec<SlotInput>,
    ) -> (u32, u32, bool, bool) {
        if self.outcome.is_some() {
            return (0, 0, false, false);
        }
        let Some(ms) = self.match_start.clone() else {
            return (0, 0, false, false);
        };
        let local_mask = ms.roster.owned_mask(self.me);
        let start_tick = self.timeline.as_ref().map_or(0, |tl| tl.history().0);
        let delay = u32::from(ms.input_delay);
        self.inputs.ensure_init(start_tick, ms.input_delay);

        let cur_before = self.timeline.as_ref().map_or(0, |tl| tl.current_tick());
        let (slowed, effective_due) = if let Some(ex) = &self.checksums.exchange {
            let need = ex.desync_tick.saturating_add(1).saturating_sub(cur_before);
            (false, due_ticks.min(need))
        } else {
            let s = self.check_slowdown(&ms, cur_before, due_ticks);
            (s, due_ticks.saturating_sub(u32::from(s)))
        };

        let mut captured: Vec<(usize, u32, SlotInput)> = Vec::new();
        let (ran, reran, stalled, current_tick) = {
            let Some(tl) = &mut self.timeline else {
                return (0, 0, false, false);
            };
            let target = tl.current_tick().saturating_add(effective_due);
            let mut next_sample_tick = tl.current_tick();
            let mut wrapped = |state: &G::State| {
                let sampled = sample(state);
                let tick = next_sample_tick;
                next_sample_tick = next_sample_tick.saturating_add(1);
                if let Some(sched) = tick.checked_add(delay) {
                    let mut idx = 0usize;
                    for slot in 0..4 {
                        if (local_mask & (1 << slot)) != 0 {
                            let inp = sampled.get(idx).copied().unwrap_or_default().clamped();
                            captured.push((slot, sched, inp));
                            idx += 1;
                        }
                    }
                }
                sampled
            };
            let adv = tl.advance_to(target, &mut wrapped);
            self.status.stalls = tl.stats().stalls;
            if let Some(from_t) = adv.rolled_back_from {
                self.status.last_rollback_depth = tl.current_tick().saturating_sub(from_t);
            }
            (adv.ran, adv.reran, adv.stalled, tl.current_tick())
        };
        for (slot, sched, inp) in captured {
            self.inputs.local_sent[slot].entry(sched).or_insert(inp);
        }
        self.update_waiting_and_reruns(&ms, effective_due, ran, stalled, reran, now_ms);
        if local_mask != 0 {
            self.maybe_send_inputs(&ms, local_mask, current_tick, now_ms);
        }
        (ran, reran, slowed, stalled)
    }

    fn maybe_send_inputs(
        &mut self,
        ms: &crate::MatchStart,
        local_mask: u8,
        current_tick: u32,
        now_ms: u64,
    ) {
        let other_players: Vec<PeerId> = ms
            .roster
            .slots
            .iter()
            .flatten()
            .copied()
            .filter(|&p| p != self.me)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        if other_players.is_empty() || !self.budget.can_send_inputs(now_ms) {
            return;
        }
        let start_tick = self.timeline.as_ref().map_or(0, |tl| tl.history().0);
        let min_floor = start_tick.saturating_add(u32::from(ms.input_delay));
        let mut runs = Vec::new();
        for slot in 0..4usize {
            if (local_mask & (1 << slot)) == 0 {
                continue;
            }
            let min_needed = other_players
                .iter()
                .map(|&p| {
                    self.inputs
                        .peer_acked
                        .get(&(p, slot as u8))
                        .map_or(min_floor, |&a| a.saturating_add(1).max(min_floor))
                })
                .min()
                .unwrap_or(min_floor);
            let prune_floor = min_needed.saturating_sub(64);
            self.inputs.local_sent[slot].retain(|&k, _| k >= prune_floor);
            let mut batch = Vec::new();
            let mut t = min_needed;
            while batch.len() < MAX_RUN_TICKS {
                let Some(&inp) = self.inputs.local_sent[slot].get(&t) else {
                    break;
                };
                batch.push(inp);
                let Some(next) = t.checked_add(1) else {
                    break;
                };
                t = next;
            }
            if !batch.is_empty() {
                runs.push(SlotRun {
                    slot: slot as u8,
                    first_tick: min_needed,
                    inputs: batch,
                });
            }
        }
        let keepalive_due = self
            .inputs
            .last_sent_ms
            .is_none_or(|t| now_ms.saturating_sub(t) >= KEEPALIVE_INTERVAL_MS);
        if runs.is_empty() && !self.inputs.acks_dirty && !keepalive_due {
            return;
        }
        let mut acks = Vec::new();
        for (slot, owner) in ms.roster.slots.iter().enumerate() {
            if let Some(peer) = *owner
                && peer != self.me
                && let Some(tick) = self.inputs.recv_contiguous[slot]
            {
                acks.push(SlotAck {
                    peer,
                    slot: slot as u8,
                    tick,
                });
            }
        }
        let (ping_stamp, advantage, echoes) = self.make_sync_fields(&other_players, now_ms);
        let dg = InputsDatagram {
            roster_epoch: ms.roster.epoch,
            current_tick,
            ping_stamp,
            advantage,
            acks,
            echoes,
            runs,
        };
        let hdr = Header {
            protocol: PROTOCOL_VERSION,
            kind: DatagramKind::Inputs,
            flags: 0,
            match_id_low: self.match_id as u32,
            sender: self.me,
        };
        if let Ok((bytes, _)) = encode_inputs_trimmed(&hdr, &dg) {
            self.outbox.push((Dest::Group(Group::Players), bytes));
            self.inputs.last_sent_ms = Some(now_ms);
            self.budget.note_inputs(now_ms);
            self.inputs.acks_dirty = false;
        }
    }
}
