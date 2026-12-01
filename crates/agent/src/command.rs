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
    Games,
    Schema {
        game: String,
    },
    Open {
        game: String,
        seed: u32,
        config: Option<Value>,
        #[serde(default)]
        sets: Vec<String>,
    },
    Step {
        session: String,
        ticks: u32,
        #[serde(default)]
        inputs: StepInputs,
    },
    Seek {
        session: String,
        tick: u32,
    },
    State {
        session: String,
        pointer: Option<String>,
    },
    Capture {
        session: String,
        dir: Option<PathBuf>,
        size: [u32; 2],
    },
    Hash {
        session: String,
    },
    Fork {
        session: String,
    },
    Save {
        session: String,
        path: PathBuf,
    },
    Load {
        path: PathBuf,
        tick: Option<u32>,
    },
    Verify {
        path: PathBuf,
    },
    Close {
        session: String,
    },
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
