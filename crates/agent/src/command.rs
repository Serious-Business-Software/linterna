//! The command set and its responses.

use game::Inputs;
use game::replay::EventRecord;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;

/// The input for a `step`: one `Inputs` held for every tick, or one per tick.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum StepInputs {
    /// Held for every tick of the step.
    Hold(Inputs),
    /// One entry per tick; its length must equal `ticks`.
    PerTick(Vec<Inputs>),
}

impl Default for StepInputs {
    fn default() -> Self {
        StepInputs::Hold(Inputs::default())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum Command {
    /// List the registered games.
    Games,
    /// A game's config JSON schema and its default config.
    Schema { game: String },
    /// Open a session on a game with a seed, a config and `--set` overrides.
    Open {
        game: String,
        seed: u32,
        config: Option<Value>,
        #[serde(default)]
        sets: Vec<String>,
    },
    /// Run a session forward some ticks, with inputs held or given per tick.
    Step {
        session: String,
        ticks: u32,
        #[serde(default)]
        inputs: StepInputs,
    },
    /// Move a session to a tick, replaying its recorded inputs.
    Seek { session: String, tick: u32 },
    /// A session's state as JSON, or the part a JSON pointer names.
    State {
        session: String,
        pointer: Option<String>,
    },
    /// Render a session's frame to a PNG and describe what was drawn.
    Capture {
        session: String,
        dir: Option<PathBuf>,
        size: [u32; 2],
    },
    /// A session's tick and state hash.
    Hash { session: String },
    /// Copy a session into a new, independent one.
    Fork { session: String },
    /// Write a session's replay to a file.
    Save { session: String, path: PathBuf },
    /// Open a session from a replay file, at a tick or at its end.
    Load { path: PathBuf, tick: Option<u32> },
    /// Re-run a replay file and report the first tick that differs.
    Verify { path: PathBuf },
    /// Close a session.
    Close { session: String },
}

/// One registered game, as `games` lists it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GameInfo {
    pub name: String,
    pub tick_rate: u32,
    pub description: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "response", rename_all = "snake_case")]
pub enum Response {
    Games {
        games: Vec<GameInfo>,
    },
    Schema {
        schema: Value,
        default_config: Value,
    },
    Opened {
        session: String,
        tick: u32,
        hash: String,
    },
    Stepped {
        tick: u32,
        hash: String,
        events: Vec<EventRecord>,
    },
    /// The answer to `seek` and `hash`.
    Tick {
        tick: u32,
        hash: String,
    },
    State {
        tick: u32,
        value: Value,
    },
    Captured {
        path: PathBuf,
        size: [u32; 2],
        description: String,
    },
    Saved {
        path: PathBuf,
        ticks: u32,
    },
    Verified {
        ok: bool,
        tick: Option<u32>,
        what: Option<String>,
    },
    Closed,
}
