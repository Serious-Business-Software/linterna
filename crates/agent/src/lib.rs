#![forbid(unsafe_code)]
//! The agent interface: one typed command set over any registered game.

pub mod branch;
pub mod command;
pub mod engine;
pub mod error;
pub mod files;
pub use game::overrides;
pub mod parse;
pub mod pointer;
pub mod query;
pub mod registry;
pub mod spatial3d;
mod widgets;

pub use command::{
    BotInfo, Command, GameInfo, GoalsAction, KeptReplay, Response, StepInputs, ToolAction,
    ToolAnswer, ToolArgs, UiContrast, UiEnvArgs, UiInputKind, UiRejected,
};
pub use engine::goals::{AGENT_MAX_RUNS, AGENT_MAX_TICKS, unknown_source};
pub use engine::walk::{Divergence, walk_replay, walk_replay_probed};
pub use engine::{Engine, NoProgress, Progress, REPORT_EVERY, within_session_limit};
pub use error::{AgentError, ErrorCode};
pub use files::FileRoot;
pub use parse::parse_command;
pub use registry::{DynSession, GameEntry, Registry, SNAPSHOT_EVERY, entry};

/// The most ticks one `step` call may run.
pub const MAX_STEP_TICKS: u32 = 1_000_000;
/// The most sessions one engine keeps open at once; `open`, `fork`, `load` and a kept `branch` are refused past it.
pub const MAX_SESSIONS: usize = 16;
/// The highest tick `seek` accepts.
pub const MAX_SEEK_TICK: u32 = 10_000_000;
