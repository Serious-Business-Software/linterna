//! The interface every simulation backend implements, plus the scenario runner.

use crate::scenario::Scenario;
use crate::world::World;
use fixed::StateHash;

#[derive(Clone)]
pub struct Snapshot {
    pub world: World,
}

pub trait Simulator {
    /// Advances one tick with the player's input and returns the new state hash.
    fn tick(&mut self, input: [i8; 2]) -> StateHash;
    fn tick_index(&self) -> u32;
    fn state_hash(&self) -> StateHash;
    fn snapshot(&self) -> Snapshot;
    fn restore(&mut self, s: &Snapshot);
}

/// Runs `ticks` ticks, feeding `scenario.input_at(sim.tick_index())` before each one.
pub fn run(sim: &mut dyn Simulator, scenario: &Scenario, ticks: u32) -> Vec<StateHash> {
    (0..ticks)
        .map(|_| {
            let input = scenario.input_at(sim.tick_index());
            sim.tick(input)
        })
        .collect()
}
