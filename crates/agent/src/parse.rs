//! Parsing a raw JSON command, with errors that say what is wrong instead of serde's untagged-enum message.

use crate::{AgentError, Command, ErrorCode};
use game::Inputs;
use serde::Deserialize;
use serde_json::Value;

/// Every command name, as the `command` field spells it.
pub const COMMAND_NAMES: [&str; 14] = [
    "games", "schema", "open", "step", "seek", "state", "capture", "hash", "fork", "save", "load",
    "verify", "close", "ui",
];

const INPUT_SHAPES: &str =
    "inputs must be one Inputs object (held for every tick) or an array of them (one per tick)";

fn bad(message: String, valid: Vec<String>) -> AgentError {
    AgentError {
        code: ErrorCode::BadInputs,
        message,
        valid,
    }
}

/// Parses one command. Malformed JSON, a missing or unknown command name, inputs that fit neither shape and any
/// other field error are all `BadInputs`; an unknown name lists the valid ones.
pub fn parse_command(json: &str) -> Result<Command, AgentError> {
    let value: Value = serde_json::from_str(json)
        .map_err(|e| bad(format!("the command is not valid JSON: {e}"), Vec::new()))?;
    let names = || COMMAND_NAMES.iter().map(|n| n.to_string()).collect();
    let name = match value.get("command") {
        Some(Value::String(n)) if COMMAND_NAMES.contains(&n.as_str()) => n.clone(),
        Some(Value::String(n)) => return Err(bad(format!("unknown command {n:?}"), names())),
        _ => {
            let message = "the command needs a \"command\" field naming it".to_string();
            return Err(bad(message, names()));
        }
    };
    if name == "step"
        && let Some(inputs) = value.get("inputs")
    {
        check_inputs(inputs)?;
    }
    Command::deserialize(&value).map_err(|e| bad(format!("command {name:?}: {e}"), Vec::new()))
}

/// Says which shape the inputs were meant to have and what is wrong with them.
fn check_inputs(inputs: &Value) -> Result<(), AgentError> {
    let wrong =
        |at: String, e: serde_json::Error| bad(format!("{INPUT_SHAPES}; {at}: {e}"), Vec::new());
    match inputs {
        Value::Object(_) => Inputs::deserialize(inputs)
            .map(drop)
            .map_err(|e| wrong("inputs".to_string(), e)),
        Value::Array(items) => items.iter().enumerate().try_for_each(|(i, item)| {
            Inputs::deserialize(item)
                .map(drop)
                .map_err(|e| wrong(format!("inputs[{i}]"), e))
        }),
        other => {
            let kind = match other {
                Value::Null => "null",
                Value::Bool(_) => "a boolean",
                Value::Number(_) => "a number",
                _ => "a string",
            };
            Err(bad(format!("{INPUT_SHAPES}, not {kind}"), Vec::new()))
        }
    }
}
