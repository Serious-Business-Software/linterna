//! The goals file (`<name>.goals.json`, rule 1): one JSON document says which game, config, bots, profiles, stops,
//! metrics, goals, parameters, budget and report options. Unknown fields are refused everywhere.

use crate::param::ParamSpec;
use crate::profile::ProfileRef;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// A goals file as written. `ResolvedFile` (DG-1b) is the validated form with defaults filled in.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GoalsFile {
    pub version: u32,
    /// The game's `Game::NAME`.
    pub game: String,
    /// The base config; the game's default when absent.
    #[serde(default)]
    pub config: Option<Value>,
    pub seed: u32,
    pub players: Vec<BotSlot>,
    pub profiles: BTreeMap<String, ProfileRef>,
    pub run: RunSpec,
    pub metrics: BTreeMap<String, MetricSpec>,
    pub goals: Vec<GoalSpec>,
    #[serde(default)]
    pub params: Vec<ParamSpec>,
    #[serde(default)]
    pub budget: Budget,
    #[serde(default)]
    pub report: ReportSpec,
}

/// A player slot a bot plays. Every slot of one file names the same bot (rule 2).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BotSlot {
    pub slot: u8,
    pub bot: String,
    /// The profile this slot plays with when a goal's profile is not its own; `"average"` when absent.
    #[serde(default)]
    pub profile: Option<String>,
}

/// How a run ends: the first stop that matches, in file order, then the tick limit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunSpec {
    pub stops: Vec<StopSpec>,
    /// The tick limit in seconds, 1 to 7200; always the last stop.
    pub max_seconds: u32,
    /// Ticks between condition-stop checks (rule 8).
    #[serde(default = "default_check_every")]
    pub check_every: u32,
}

fn default_check_every() -> u32 {
    6
}

/// One stop, or the thing a `TimeTo` metric times.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum StopSpec {
    /// A tick's event matching this.
    Event(EventMatch),
    /// A replay-query condition text such as `/x >= 1000`, checked every `check_every` ticks.
    Condition(String),
    /// `Game::run_end` returning a summary.
    RunEnd,
}

/// An event by kind, and optionally its id and value.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventMatch {
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<i32>,
}

/// One integer (or nothing) extracted from a run (rule 10).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum MetricSpec {
    /// Ticks until the stop first happens; "not reached" when it never does.
    TimeTo(StopSpec),
    /// Matching events over the run.
    Count(EventMatch),
    /// The integer at a pointer when the run stops.
    Final(String),
    /// The index of the stop that ended the run.
    StoppedBy,
    /// The named number of the last matching event's `id` or `value`.
    Category {
        event: String,
        field: Field,
        names: BTreeMap<String, i64>,
    },
    /// The integer at a pointer when the run stops, for difficulty curves (at most one per file).
    Progress(String),
}

/// Which number of an event a `Category` reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Field {
    Id,
    Value,
}

/// A statistic of one metric over one profile's runs, compared with a target.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GoalSpec {
    pub name: String,
    pub profile: String,
    pub metric: String,
    pub stat: Stat,
    pub target: Target,
    pub unit: Unit,
    #[serde(default = "default_weight")]
    pub weight: u32,
}

fn default_weight() -> u32 {
    1
}

/// The statistic a goal takes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Stat {
    /// The nearest-rank percentile, 1 to 99.
    Percentile(u32),
    /// The mean (not on `TimeTo` metrics).
    Mean,
    /// Runs per 1000 matching the predicate.
    Rate(Predicate),
}

/// What makes a run count for a `Rate`. Numbers are in the goal's unit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Predicate {
    /// A `TimeTo` metric that was reached.
    Reached,
    AtLeast(i64),
    AtMost(i64),
    Equals(i64),
    /// A `Category` metric with this name.
    Is(String),
}

/// The range a goal's statistic should fall in, in the goal's unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Target {
    Between(i64, i64),
    AtMost(i64),
    AtLeast(i64),
}

/// The unit of a goal's target and predicate numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    Ticks,
    Seconds,
    PerMille,
    Count,
    Raw,
}

/// How much work a tune may do (rule 22a).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Budget {
    #[serde(default = "default_runs_per_eval")]
    pub runs_per_eval: u32,
    /// Required for a file with parameters.
    #[serde(default)]
    pub max_runs: Option<u64>,
    #[serde(default)]
    pub jobs: Option<u32>,
}

fn default_runs_per_eval() -> u32 {
    200
}

impl Default for Budget {
    fn default() -> Budget {
        Budget {
            runs_per_eval: default_runs_per_eval(),
            max_runs: None,
            jobs: None,
        }
    }
}

/// What the report draws beyond its goal tables.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReportSpec {
    #[serde(default)]
    pub heat_maps: Vec<HeatMapSpec>,
}

/// A heat map of where matching events happened (rule 18).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeatMapSpec {
    pub name: String,
    pub event: EventMatch,
    /// For an event emitted without a position: a state pointer holding a `serde_pos` position or an `[x, y]`
    /// integer pair in whole units.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pointer: Option<String>,
    /// The cell size in world units, an exact decimal.
    pub cell: String,
    /// `[[min_x, min_y], [max_x, max_y]]` in world units; the bounding box of the positions when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bounds: Option<[[String; 2]; 2]>,
    #[serde(default)]
    pub over_capture: bool,
}
