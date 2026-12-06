#![forbid(unsafe_code)]

pub mod cpu;
pub mod grid;
pub mod interact;
pub mod player;
pub mod scenario;
pub mod seek;
pub mod simulator;
pub mod spawn;
pub mod steer;
pub mod world;

pub use cpu::{CpuSim, Threads};
pub use player::move_player;
pub use scenario::{
    Arena, EnemyParams, PlayerParams, Resolved, Scenario, ScenarioError, ScriptSegment, Spawn,
    load_scenario, scenario_schema,
};
pub use simulator::{Simulator, Snapshot, run};
pub use spawn::spawn_position;
pub use world::{Horde, Player, STATE_ALIVE, World, spawn_world};
