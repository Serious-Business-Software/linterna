//! Rollback timeline core: confirmed history, speculative ring, advancing, rollback and stalls (rules 4 to 7, 12, 42).

mod history;

use crate::{MatchStart, NetError, Roster, SlotInput, merge, predict};
use fixed::StateHash;
use game::launch::LaunchContext;
use game::replay::GameReplay;
use game::session::{Session, SessionError, prepare_inputs};
use game::{Event, EventPositions, EventPositions3d, Game, Inputs, StateHasher, TickCtx, UiAction};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};

/// Lookback horizon of raw per-slot inputs kept after confirmation before pruning to sparse history.
const KNOWN_RETAIN_TICKS: u32 = 256;
/// Maximum ticks ahead of `current + P` accepted by [`Timeline::add_input`] (rule 36).
pub(crate) const MAX_INPUT_AHEAD: u32 = 64;

/// Summary of what a single `Timeline::advance_to` call did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Advance {
    pub ran: u32,
    pub reran: u32,
    pub rolled_back_from: Option<u32>,
    pub stalled: bool,
}

/// Cumulative counters for a [`Timeline`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TimelineStats {
    pub ticks_run: u64,
    pub ticks_rerun: u64,
    pub rollbacks: u64,
    pub deepest_rollback: u32,
    pub stalls: u64,
}

/// Events emitted by one simulated tick, tagged with the tick index and whether that tick is confirmed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TickEventsAt {
    pub tick: u32,
    pub events: Vec<Event>,
    pub positions: EventPositions,
    pub positions_3d: EventPositions3d,
    pub confirmed: bool,
}

struct RingEntry<S> {
    tick: u32,
    state_before: S,
    slots: [SlotInput; 4],
    present: u8,
    merged: Inputs,
    hash: StateHash,
    events: Vec<Event>,
    positions: EventPositions,
    positions_3d: EventPositions3d,
}

/// The rollback core for one game: confirmed history plus a speculative ring. Pure and I/O-free.
pub struct Timeline<G: Game> {
    config: serde_json::Value,
    seed: u32,
    launch: Option<LaunchContext>,
    roster: Roster,
    local: u8,
    input_delay: u8,
    prediction: u8,
    start_tick: u32,
    resumed: bool,
    current: u32,
    state: G::State,
    known: [BTreeMap<u32, SlotInput>; 4],
    inputs_confirmed: Option<u32>,
    ring: VecDeque<RingEntry<G::State>>,
    confirmed_inputs: Vec<Inputs>,
    confirmed_hashes: Vec<StateHash>,
    confirmed_events: Vec<(Vec<Event>, EventPositions, EventPositions3d)>,
    confirmed_ui: BTreeMap<(u32, usize), UiAction>,
    last_events: Vec<TickEventsAt>,
    pending_confirmed_events: Vec<TickEventsAt>,
    forced_rollback_from: Option<u32>,
    stats: TimelineStats,
}

impl<G: Game> Timeline<G> {
    /// Creates a timeline at tick 0 from the agreed [`MatchStart`] and local slot bitmask `local` (rules 2, 4, 5).
    pub fn new(start: &MatchStart, local: u8) -> Result<Timeline<G>, NetError> {
        Self::validate_start(start, local)?;
        let session = Session::<G>::from_json_launched(
            start.config.clone(),
            start.seed,
            start.launch.clone(),
            u32::MAX,
        )
        .map_err(|e| NetError::Config(e.to_string()))?;
        Ok(Self::build(
            start,
            local,
            0,
            session.state().clone(),
            session.launch().cloned(),
            false,
        ))
    }

    /// Creates a timeline whose confirmed history starts at `tick` from a transferred `state` (rule 39).
    pub fn resumed(
        start: &MatchStart,
        local: u8,
        tick: u32,
        state: G::State,
    ) -> Result<Timeline<G>, NetError> {
        Self::validate_start(start, local)?;
        let session = Session::<G>::resume_launched(
            start.config.clone(),
            start.seed,
            tick,
            state.clone(),
            start.launch.clone(),
            u32::MAX,
        )
        .map_err(|e| NetError::Config(e.to_string()))?;
        Ok(Self::build(
            start,
            local,
            tick,
            state,
            session.launch().cloned(),
            true,
        ))
    }

    fn validate_start(start: &MatchStart, local: u8) -> Result<(), NetError> {
        start.validate()?;
        if start.game != G::NAME {
            return Err(NetError::Config(format!(
                "match start is for game {:?}, expected {:?}",
                start.game,
                G::NAME
            )));
        }
        if local & !0b1111 != 0 {
            return Err(NetError::Config(format!(
                "local slot mask {local:#x} has bits outside 0..4"
            )));
        }
        Ok(())
    }

    fn build(
        start: &MatchStart,
        local: u8,
        start_tick: u32,
        state: G::State,
        launch: Option<LaunchContext>,
        resumed: bool,
    ) -> Timeline<G> {
        let mut known: [BTreeMap<u32, SlotInput>; 4] = Default::default();
        for t in start_tick..u32::from(start.input_delay) {
            let present = start.roster.present_at(t);
            for (slot, slot_map) in known.iter_mut().enumerate() {
                if (present & (1 << slot)) != 0 {
                    slot_map.insert(t, SlotInput::default());
                }
            }
        }
        let mut tl = Timeline {
            config: start.config.clone(),
            seed: start.seed,
            launch,
            roster: start.roster.clone(),
            local,
            input_delay: start.input_delay,
            prediction: start.prediction,
            start_tick,
            resumed,
            current: start_tick,
            state,
            known,
            inputs_confirmed: start_tick.checked_sub(1),
            ring: VecDeque::new(),
            confirmed_inputs: Vec::new(),
            confirmed_hashes: Vec::new(),
            confirmed_events: Vec::new(),
            confirmed_ui: BTreeMap::new(),
            last_events: Vec::new(),
            pending_confirmed_events: Vec::new(),
            forced_rollback_from: None,
            stats: TimelineStats::default(),
        };
        tl.refresh_inputs_confirmed();
        tl
    }

    /// Records `slot`'s input for `tick`. Ignores inputs for slots absent on `tick` and identical repeats; returns
    /// [`NetError::Conflict`] for a different input on a known tick and [`NetError::TooFarAhead`] past `current + P + 64`.
    pub fn add_input(&mut self, slot: usize, tick: u32, input: SlotInput) -> Result<(), NetError> {
        if slot >= 4 {
            return Err(NetError::InvalidSlot { slot });
        }
        let max = self
            .current
            .saturating_add(u32::from(self.prediction))
            .saturating_add(MAX_INPUT_AHEAD);
        if tick > max {
            return Err(NetError::TooFarAhead { slot, tick, max });
        }
        if (self.roster.present_at(tick) & (1 << slot)) == 0 {
            return Ok(());
        }
        let clean = input.clamped();
        if let Some(&existing) = self.known[slot].get(&tick) {
            return if existing == clean {
                Ok(())
            } else {
                Err(NetError::Conflict { slot, tick })
            };
        }
        if let Some(matches) = history::matches_confirmed_slot(
            self.start_tick,
            &self.confirmed_inputs,
            &self.confirmed_ui,
            slot,
            tick,
            clean,
        ) {
            return if matches {
                Ok(())
            } else {
                Err(NetError::Conflict { slot, tick })
            };
        }
        if tick < self.start_tick {
            return Ok(());
        }
        self.known[slot].insert(tick, clean);
        self.refresh_inputs_confirmed();
        self.confirm_matching_prefix();
        Ok(())
    }

    /// Requests that the next [`Timeline::advance_to`] force a rollback restore and re-run through
    /// `reconcile_ring` starting at or before `tick`, even when every input matches what was predicted
    /// (used by [`crate::sync_test`], rule 8).
    ///
    /// Refuses any `tick` outside the current speculative ring (already confirmed / deeper than the
    /// prediction window, or at/past `current_tick()`) with [`NetError::RollbackOutOfWindow`].
    pub fn force_rollback_from(&mut self, tick: u32) -> Result<(), NetError> {
        let oldest_in_ring = self.ring.front().map(|e| e.tick);
        if oldest_in_ring.is_none_or(|oldest| tick < oldest) || tick >= self.current {
            return Err(NetError::RollbackOutOfWindow {
                tick,
                oldest_in_ring,
                current: self.current,
            });
        }
        self.forced_rollback_from = Some(
            self.forced_rollback_from
                .map_or(tick, |prev| prev.min(tick)),
        );
        Ok(())
    }

    /// Runs any rollback re-run (rule 7) then up to `P + 1` new ticks toward `target`, never past `C + P` (rules 4
    /// to 7). Before each new tick `t`, calls `sample` with the state before `t` and schedules its outputs for `t + D`.
    pub fn advance_to(
        &mut self,
        target: u32,
        sample: &mut dyn FnMut(&G::State) -> Vec<SlotInput>,
    ) -> Advance {
        self.last_events.clear();
        let forced = self.forced_rollback_from.take();
        let (reran, rolled_back_from) = self.reconcile_ring(forced);
        let mut ran = 0u32;
        let mut stalled = false;
        let max_new = u32::from(self.prediction) + 1;
        while self.current < target && ran < max_new {
            if !self.can_run_tick(self.current) {
                stalled = true;
                self.stats.stalls += 1;
                break;
            }
            self.run_new_tick(sample);
            ran += 1;
        }
        Advance {
            ran,
            reran,
            rolled_back_from,
            stalled,
        }
    }

    /// Number of ticks the shown state has run.
    pub fn current_tick(&self) -> u32 {
        self.current
    }

    /// Highest tick that has BOTH had every present slot's input received locally AND been simulated
    /// and committed to this timeline's confirmed history (`start_tick + confirmed_inputs.len() - 1`),
    /// or `None` before any confirmed tick exists.
    ///
    /// For a timeline created with [`Timeline::resumed`] at `start_tick > 0` before any new ticks
    /// are committed, this returns `Some(start_tick - 1)`.
    ///
    /// Note the two distinct frontiers callers (such as RN-13 time sync and RN-15b/rule 22 agreed end)
    /// must not confuse:
    /// - **This method (`confirmed()`)** is the local **confirmed-and-run** tick frontier: every tick
    ///   `<= confirmed()` has merged inputs, a final state hash, and final events stored in
    ///   [`Timeline::history`]. It never exceeds `current_tick().checked_sub(1)`.
    /// - **Inputs received** (the internal `inputs_confirmed` frontier used for the prediction-window
    ///   stall check `C + P` in rule 6) can lead `confirmed()` when inputs for future ticks have
    ///   already arrived (for example, pre-filled idle ticks `0..D` before tick 0 runs).
    /// - **Inputs acknowledged by remote members** are not tracked by `Timeline`; `Peer` tracks
    ///   per-member acknowledgements separately for input-run trimming (rule 17) and agreed-end
    ///   completion (rule 22).
    pub fn confirmed(&self) -> Option<u32> {
        let end = u64::from(self.start_tick) + self.confirmed_inputs.len() as u64;
        end.checked_sub(1).and_then(|t| u32::try_from(t).ok())
    }

    /// The shown (speculative) state after `current_tick()` ticks.
    pub fn state(&self) -> &G::State {
        &self.state
    }

    /// Confirmed state hash after `tick`, if `tick` is in the held confirmed history.
    pub fn confirmed_hash(&self, tick: u32) -> Option<StateHash> {
        let idx = tick.checked_sub(self.start_tick)? as usize;
        self.confirmed_hashes.get(idx).copied()
    }

    /// Events of ticks run or re-run by the last [`Timeline::advance_to`], tagged with whether each is confirmed.
    pub fn take_events(&mut self) -> Vec<TickEventsAt> {
        std::mem::take(&mut self.last_events)
    }

    /// Events of every tick newly confirmed since the last call, in tick order (rule 42).
    pub fn take_confirmed_events(&mut self) -> Vec<TickEventsAt> {
        std::mem::take(&mut self.pending_confirmed_events)
    }

    /// The confirmed history as a standard replay (rule 22); `None` for a resumed timeline.
    pub fn record(&self) -> Option<GameReplay> {
        if self.resumed {
            return None;
        }
        Some(history::build_replay::<G>(
            &self.config,
            self.seed,
            &self.launch,
            &self.confirmed_inputs,
            &self.confirmed_hashes,
            &self.confirmed_events,
        ))
    }

    /// The first confirmed tick held (0, or the resume tick) and the confirmed inputs and hashes from it.
    pub fn history(&self) -> (u32, &[Inputs], &[StateHash]) {
        (
            self.start_tick,
            &self.confirmed_inputs,
            &self.confirmed_hashes,
        )
    }

    /// A [`Session`] holding the confirmed history, re-simulated from tick 0.
    pub fn to_session(&self, snapshot_every: u32) -> Result<Session<G>, SessionError> {
        if self.resumed {
            return Err(SessionError::Resumed {
                start: self.start_tick,
            });
        }
        history::build_session(
            &self.config,
            self.seed,
            &self.launch,
            &self.confirmed_inputs,
            snapshot_every,
        )
    }

    /// Cumulative timeline statistics.
    pub fn stats(&self) -> TimelineStats {
        self.stats
    }

    fn tick_inputs_known(&self, tick: u32) -> bool {
        let present = self.roster.present_at(tick);
        (0..4).all(|s| (present & (1 << s)) == 0 || self.known[s].contains_key(&tick))
    }

    fn refresh_inputs_confirmed(&mut self) {
        let Some(mut next) = self
            .inputs_confirmed
            .map_or(Some(self.start_tick), |c| c.checked_add(1))
        else {
            return;
        };
        while self.tick_inputs_known(next) {
            if self.roster.present_at(next) == 0 {
                match self.next_roster_change(next) {
                    Some(t) => {
                        self.inputs_confirmed = Some(t - 1);
                        next = t;
                        continue;
                    }
                    None => {
                        self.inputs_confirmed = Some(u32::MAX);
                        break;
                    }
                }
            }
            self.inputs_confirmed = Some(next);
            let Some(n) = next.checked_add(1) else {
                break;
            };
            next = n;
        }
    }

    fn next_roster_change(&self, after: u32) -> Option<u32> {
        self.roster
            .changes
            .iter()
            .flatten()
            .map(|&(t, _)| t)
            .filter(|&t| t > after)
            .min()
    }

    fn can_run_tick(&self, tick: u32) -> bool {
        let p = u64::from(self.prediction);
        match self.inputs_confirmed {
            Some(c) => u64::from(tick) <= u64::from(c) + p,
            None => u64::from(tick) < u64::from(self.start_tick) + p,
        }
    }

    fn resolve_tick_inputs(&self, tick: u32) -> ([SlotInput; 4], u8) {
        let present = self.roster.present_at(tick);
        let mut slots = [SlotInput::default(); 4];
        for (slot, dst) in slots.iter_mut().enumerate() {
            if (present & (1 << slot)) == 0 {
                continue;
            }
            *dst = match self.known[slot].get(&tick) {
                Some(&inp) => inp,
                None => self.known[slot]
                    .range(..tick)
                    .next_back()
                    .map_or(SlotInput::default(), |(_, last)| predict(last)),
            };
        }
        (slots, present)
    }

    fn confirm_matching_prefix(&mut self) {
        self.confirm_matching_prefix_before(self.forced_rollback_from);
    }

    fn confirm_matching_prefix_before(&mut self, stop_at: Option<u32>) {
        while let Some(front) = self.ring.front() {
            let tick = front.tick;
            if stop_at.is_some_and(|limit| tick >= limit) {
                break;
            }
            if !self.tick_inputs_known(tick) {
                break;
            }
            let (slots, present) = self.resolve_tick_inputs(tick);
            if front.slots != slots || front.present != present {
                break;
            }
            let entry = self.ring.pop_front().expect("checked non-empty");
            self.commit_confirmed(
                entry.tick,
                entry.slots,
                entry.present,
                entry.merged,
                entry.hash,
                entry.events,
                entry.positions,
                entry.positions_3d,
            );
        }
    }

    fn reconcile_ring(&mut self, force_from: Option<u32>) -> (u32, Option<u32>) {
        self.confirm_matching_prefix_before(force_from);
        let mismatch = self.ring.iter().position(|entry| {
            let (slots, present) = self.resolve_tick_inputs(entry.tick);
            entry.slots != slots || entry.present != present
        });
        let forced = force_from.and_then(|ft| self.ring.iter().position(|entry| entry.tick == ft));
        let idx = match (mismatch, forced) {
            (Some(m), Some(f)) => Some(m.min(f)),
            (a, b) => a.or(b),
        };
        let Some(idx) = idx else {
            return (0, None);
        };
        let rollback_tick = self.ring[idx].tick;
        self.state = self.ring[idx].state_before.clone();
        self.ring.truncate(idx);
        let depth = self.current - rollback_tick;
        self.stats.rollbacks += 1;
        self.stats.deepest_rollback = self.stats.deepest_rollback.max(depth);
        for tick in rollback_tick..self.current {
            self.step_tick(tick, true);
        }
        (depth, Some(rollback_tick))
    }

    fn run_new_tick(&mut self, sample: &mut dyn FnMut(&G::State) -> Vec<SlotInput>) {
        let tick = self.current;
        if self.local != 0 {
            let mut sampled = sample(&self.state).into_iter();
            let sched = tick.checked_add(u32::from(self.input_delay));
            for slot in (0..4).filter(|s| (self.local & (1 << s)) != 0) {
                let inp = sampled.next().unwrap_or_default().clamped();
                if let Some(sched_tick) = sched
                    && (self.roster.present_at(sched_tick) & (1 << slot)) != 0
                {
                    self.known[slot].entry(sched_tick).or_insert(inp);
                }
            }
            self.refresh_inputs_confirmed();
        }
        self.step_tick(tick, false);
    }

    fn step_tick(&mut self, tick: u32, is_rerun: bool) {
        let (slots, present) = self.resolve_tick_inputs(tick);
        let confirm_now = self.ring.is_empty() && self.tick_inputs_known(tick);
        let state_before = (!confirm_now).then(|| self.state.clone());
        let (merged_raw, candidates) = merge(&slots, present);
        let (prepared, _) = prepare_inputs::<G>(&self.state, &merged_raw, &candidates);
        let mut ctx = TickCtx::new(self.seed, tick);
        G::tick(&mut self.state, &prepared, &mut ctx);
        let hash = hash_state::<G>(&self.state);
        let events = ctx.events().to_vec();
        let positions = ctx.event_positions().clone();
        let positions_3d = ctx.event_positions_3d().clone();
        if is_rerun {
            self.stats.ticks_rerun += 1;
        } else {
            self.current += 1;
            self.stats.ticks_run += 1;
        }
        self.last_events.push(TickEventsAt {
            tick,
            events: events.clone(),
            positions: positions.clone(),
            positions_3d: positions_3d.clone(),
            confirmed: confirm_now,
        });
        if let Some(before) = state_before {
            self.ring.push_back(RingEntry {
                tick,
                state_before: before,
                slots,
                present,
                merged: prepared,
                hash,
                events,
                positions,
                positions_3d,
            });
        } else {
            self.commit_confirmed(
                tick,
                slots,
                present,
                prepared,
                hash,
                events,
                positions,
                positions_3d,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn commit_confirmed(
        &mut self,
        tick: u32,
        slots: [SlotInput; 4],
        present: u8,
        merged: Inputs,
        hash: StateHash,
        events: Vec<Event>,
        positions: EventPositions,
        positions_3d: EventPositions3d,
    ) {
        self.confirmed_inputs.push(merged);
        self.confirmed_hashes.push(hash);
        self.pending_confirmed_events.push(TickEventsAt {
            tick,
            events: events.clone(),
            positions: positions.clone(),
            positions_3d: positions_3d.clone(),
            confirmed: true,
        });
        self.confirmed_events
            .push((events, positions, positions_3d));
        for (slot, input) in slots.iter().enumerate() {
            if (present & (1 << slot)) != 0
                && let Some(action) = input.ui
            {
                self.confirmed_ui.insert((tick, slot), action);
            }
        }
        let keep_from = tick.saturating_sub(KNOWN_RETAIN_TICKS);
        for slot_map in &mut self.known {
            let anchor = slot_map.range(..=tick).next_back().map(|(&k, _)| k);
            let floor = anchor.map_or(keep_from, |a| a.min(keep_from));
            slot_map.retain(|&k, _| k >= floor);
        }
    }
}

fn hash_state<G: Game>(state: &G::State) -> StateHash {
    let mut h = StateHasher::new();
    G::hash(state, &mut h);
    h.finish()
}
