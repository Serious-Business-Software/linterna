#![forbid(unsafe_code)]
//! Design by goals: state what play should feel like as numbers, have bots with human skill profiles play the game
//! headlessly, and let a tuner find config values that meet the targets (contract
//! `docs/superpowers/specs/2026-12-17-design-by-goals-contract.md`). Everything that decides a number is integer
//! arithmetic, so every report reproduces exactly.

pub mod accuracy;
pub mod bot;
pub mod budget;
pub mod conformance;
pub mod crank;
pub mod curve;
pub mod digest;
pub mod error;
pub mod evaluate;
pub mod exec;
pub mod file;
pub mod goal_check;
pub mod heat;
pub mod keep;
pub mod metrics;
pub mod output;
pub mod param;
pub mod presets;
pub mod profile;
pub mod rates;
pub mod record;
pub mod report;
pub mod report_md;
pub mod reproduce;
pub mod resolve;
pub mod run;
pub mod runner;
pub mod search_log;
pub mod skill;
pub mod stats;
pub mod status;
pub mod svg;
pub mod tune;

pub use bot::{Bot, STREAM_BOT, STREAM_GAME, STREAM_SAMPLE, bot_seed, game_seed};
pub use crank::CrankIntent;
pub use error::GoalsError;
pub use file::{
    BotSlot, Budget, EventMatch, Field, GoalSpec, GoalsFile, HeatMapSpec, MetricSpec, Predicate,
    ReportSpec, RunSpec, Stat, StopSpec, Target, Unit,
};
pub use goal_check::{MAX_PARAMS, MAX_RUNS, MIN_RUNS};
pub use param::{Candidate, Encoding, Grid, MAX_GRID, ParamKind, ParamSpec};
pub use presets::PRESETS;
pub use profile::{Hands, ProfileRef, ProfileSpec};
pub use record::RunRecord;
pub use resolve::{ResolvedFile, ResolvedGoal, resolve};
pub use run::{RunOutcome, event_matches, play};
pub use runner::{GoalRunner, runner};
pub use skill::{Intent, SkillProfile, Skilled, TickProfile, ms_to_ticks};
