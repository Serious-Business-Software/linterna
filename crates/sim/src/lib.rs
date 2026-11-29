#![forbid(unsafe_code)]

pub mod scenario;

pub use scenario::{
    Arena, EnemyParams, PlayerParams, Resolved, Scenario, ScenarioError, ScriptSegment, Spawn,
    load_scenario, scenario_schema,
};
