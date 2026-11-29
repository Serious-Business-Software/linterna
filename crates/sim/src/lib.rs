#![forbid(unsafe_code)]

pub mod player;
pub mod scenario;
pub mod spawn;
pub mod world;

pub use player::move_player;
pub use scenario::{
    Arena, EnemyParams, PlayerParams, Resolved, Scenario, ScenarioError, ScriptSegment, Spawn,
    load_scenario, scenario_schema,
};
pub use spawn::spawn_position;
pub use world::{Horde, Player, STATE_ALIVE, World, spawn_world};
