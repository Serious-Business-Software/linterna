//! Periodic snapshots and seeking to any tick by restoring the nearest one and re-simulating.

use crate::scenario::Scenario;
use crate::simulator::{Simulator, Snapshot};
use fixed::StateHash;

/// Why a seek could not be done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeekError {
    /// The target is earlier than the earliest snapshot.
    NoSnapshot { tick: u32 },
}

/// Snapshots taken every `every` ticks. `new` snapshots the simulator's current tick, so
/// every tick from there on can be reached.
pub struct Timeline {
    every: u32,
    snaps: Vec<Snapshot>,
}

impl Timeline {
    /// Starts a timeline with a snapshot of `sim` as it is now. `every` is clamped to at least 1.
    pub fn new(sim: &dyn Simulator, every: u32) -> Timeline {
        Timeline {
            every: every.max(1),
            snaps: vec![sim.snapshot()],
        }
    }

    /// Keeps a snapshot when `sim.tick_index()` is a multiple of `every` (replacing any earlier
    /// snapshot of the same tick, so a timeline stays sorted after a rewind).
    pub fn record(&mut self, sim: &dyn Simulator) {
        let t = sim.tick_index();
        if !t.is_multiple_of(self.every) {
            return;
        }
        self.snaps.retain(|s| s.world.tick < t);
        self.snaps.push(sim.snapshot());
    }

    /// Puts `sim` at `tick` and returns its hash: restores the latest snapshot at or before
    /// `tick`, then ticks forward with `inputs[t]` (absolute tick `t`, `[0, 0]` past the end) if
    /// given, else with the scenario script. Errors when no snapshot at or before `tick` exists.
    pub fn seek(
        &self,
        sim: &mut dyn Simulator,
        scenario: &Scenario,
        inputs: Option<&[[i8; 2]]>,
        tick: u32,
    ) -> Result<StateHash, SeekError> {
        let snap = self
            .snaps
            .iter()
            .rev()
            .find(|s| s.world.tick <= tick)
            .ok_or(SeekError::NoSnapshot { tick })?;
        sim.restore(snap);
        while sim.tick_index() < tick {
            let t = sim.tick_index();
            let input = match inputs {
                Some(v) => v.get(t as usize).copied().unwrap_or([0, 0]),
                None => scenario.input_at(t),
            };
            sim.tick(input);
        }
        Ok(sim.state_hash())
    }
}
