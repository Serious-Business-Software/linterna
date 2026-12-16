//! Rollback timeline core: initialization, input buffering and frontier tracking (rules 2, 4, 5, 14).

use crate::{MatchStart, NetError, Roster, SlotInput};
use fixed::StateHash;
use game::session::Session;
use game::{Game, Inputs};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Maximum ticks ahead of `current + P` accepted by [`Timeline::add_input`] (rule 36).
const MAX_INPUT_AHEAD: u32 = 64;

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

/// The rollback core for one game: confirmed history plus a speculative ring. Pure and I/O-free.
pub struct Timeline<G: Game> {
    roster: Roster,
    prediction: u8,
    start_tick: u32,
    current: u32,
    state: G::State,
    known: [BTreeMap<u32, SlotInput>; 4],
    inputs_confirmed: Option<u32>,
    confirmed_inputs: Vec<Inputs>,
    confirmed_hashes: Vec<StateHash>,
    stats: TimelineStats,
}

impl<G: Game> Timeline<G> {
    /// Creates a timeline at tick 0 from the agreed [`MatchStart`] and local slot bitmask `local` (rules 2, 4, 5).
    pub fn new(start: &MatchStart, local: u8) -> Result<Timeline<G>, NetError> {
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
        let session = Session::<G>::from_json_launched(
            start.config.clone(),
            start.seed,
            start.launch.clone(),
            u32::MAX,
        )
        .map_err(|e| NetError::Config(e.to_string()))?;

        let mut known: [BTreeMap<u32, SlotInput>; 4] = Default::default();
        for t in 0..u32::from(start.input_delay) {
            let present = start.roster.present_at(t);
            for (slot, slot_map) in known.iter_mut().enumerate() {
                if (present & (1 << slot)) != 0 {
                    slot_map.insert(t, SlotInput::default());
                }
            }
        }
        let mut tl = Timeline {
            roster: start.roster.clone(),
            prediction: start.prediction,
            start_tick: 0,
            current: 0,
            state: session.state().clone(),
            known,
            inputs_confirmed: None,
            confirmed_inputs: Vec::new(),
            confirmed_hashes: Vec::new(),
            stats: TimelineStats::default(),
        };
        tl.refresh_inputs_confirmed();
        Ok(tl)
    }

    /// Records `slot`'s input for `tick`. Rejects out-of-range slots and ticks past `current + P + 64`; ignores
    /// inputs for slots absent on `tick` (rules 14, 36).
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
        self.known[slot].entry(tick).or_insert(clean);
        self.refresh_inputs_confirmed();
        Ok(())
    }

    /// Number of ticks the shown state has run.
    pub fn current_tick(&self) -> u32 {
        self.current
    }

    /// Highest confirmed tick committed to confirmed history, or `None` before any.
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
}
