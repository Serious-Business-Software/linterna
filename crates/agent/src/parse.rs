//! Parsing a raw JSON command, with errors that say what is wrong instead of serde's untagged-enum message.

use crate::spatial3d::{CaptureCamera3d, CapturePassArg};
use crate::{AgentError, Command, ErrorCode, ToolAction};
use game::{Inputs, UiDir};
use serde::Deserialize;
use serde_json::Value;

/// Every command name, as the `command` field spells it.
pub const COMMAND_NAMES: [&str; 21] = [
    "games",
    "schema",
    "open",
    "step",
    "seek",
    "state",
    "capture",
    "hash",
    "fork",
    "save",
    "load",
    "verify",
    "repro",
    "close",
    "ui",
    "goals",
    "query",
    "branch",
    "inspect_3d",
    "spatial_check",
    "tool",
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
    let mut value: Value = serde_json::from_str(json)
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
    let mut navigate = Vec::new();
    if (name == "step" || name == "branch")
        && let Some(inputs) = value.get_mut("inputs")
    {
        navigate = sugar(inputs)?;
        check_inputs(inputs)?;
    }
    let mut max_events = None;
    if name == "step"
        && let Some(raw) = value.as_object_mut().and_then(|o| o.remove("max_events"))
    {
        max_events = parse_max_events(&raw)?;
    }
    let mut compact = false;
    if name == "save"
        && let Some(raw) = value.as_object_mut().and_then(|o| o.remove("compact"))
    {
        compact = parse_compact(&raw)?;
    }
    let (mut camera_3d, mut pass) = (None, None);
    if name == "capture"
        && let Some(obj) = value.as_object_mut()
    {
        camera_3d = take_capture_opt::<CaptureCamera3d>(obj, "camera_3d")?;
        pass = take_capture_opt::<CapturePassArg>(obj, "pass")?;
    }
    if name == "branch" && navigate.iter().any(Option::is_some) {
        let message =
            "branch inputs cannot navigate (it needs each tick's state); activate a widget by key";
        return Err(bad(message.to_string(), Vec::new()));
    }
    let command = Command::deserialize(&value)
        .map_err(|e| bad(format!("command {name:?}: {e}"), Vec::new()))?;
    if let Command::Tool { action, .. } = &command {
        check_tool_fields(*action, &value)?;
    }
    Ok(match command {
        Command::Step {
            session,
            ticks,
            inputs,
        } if navigate.iter().any(Option::is_some) || max_events.is_some() => {
            Command::StepNavigate {
                session,
                ticks,
                inputs,
                navigate,
                max_events,
            }
        }
        Command::Save { session, path } if compact => Command::SaveCompact { session, path },
        Command::Capture { session, dir, size } if camera_3d.is_some() || pass.is_some() => {
            Command::Capture3d {
                session,
                dir,
                size,
                camera_3d,
                pass,
            }
        }
        other => other,
    })
}

/// Refuses a field the action does not take, which would otherwise do nothing and say nothing.
fn check_tool_fields(action: ToolAction, command: &Value) -> Result<(), AgentError> {
    let fields = action.fields();
    let known = |key: &str| ["command", "action"].contains(&key) || fields.contains(&key);
    let given = command.as_object().into_iter().flatten();
    for (key, value) in given {
        if !known(key) && !value.is_null() {
            let action = serde_json::to_value(action).unwrap_or_default();
            let message =
                format!("command \"tool\": {key:?} is not a field of the action {action}");
            return Err(bad(message, fields.iter().map(|f| f.to_string()).collect()));
        }
    }
    Ok(())
}

fn take_capture_opt<T: for<'de> Deserialize<'de>>(
    obj: &mut serde_json::Map<String, Value>,
    key: &str,
) -> Result<Option<T>, AgentError> {
    let Some(raw) = obj.remove(key) else {
        return Ok(None);
    };
    if raw.is_null() {
        return Ok(None);
    }
    T::deserialize(&raw)
        .map(Some)
        .map_err(|e| bad(format!("command \"capture\": {key}: {e}"), Vec::new()))
}

fn parse_compact(raw: &Value) -> Result<bool, AgentError> {
    match raw {
        Value::Null => Ok(false),
        Value::Bool(b) => Ok(*b),
        other => {
            let message =
                format!("command \"save\": compact must be a boolean or null, not {other}");
            Err(bad(message, Vec::new()))
        }
    }
}

fn parse_max_events(raw: &Value) -> Result<Option<u32>, AgentError> {
    match raw {
        Value::Null => Ok(None),
        Value::Number(n) => {
            let Some(u) = n.as_u64().and_then(|v| u32::try_from(v).ok()) else {
                let message = format!(
                    "command \"step\": max_events must be a non-negative integer up to {}, not {raw}",
                    u32::MAX
                );
                return Err(bad(message, Vec::new()));
            };
            Ok(Some(u))
        }
        other => {
            let message = format!(
                "command \"step\": max_events must be a non-negative integer or null, not {other}"
            );
            Err(bad(message, Vec::new()))
        }
    }
}

const DIRS: [(&str, UiDir); 4] = [
    ("up", UiDir::Up),
    ("down", UiDir::Down),
    ("left", UiDir::Left),
    ("right", UiDir::Right),
];

/// Resolves the agent's UI sugar in place, before the inputs are read: a widget named by key in a recorded form
/// (`{"activate": "inventory.slot#3"}`) becomes its id, and `{"navigate": "down"}` is taken out of the inputs and
/// returned, one entry per inputs object, for the engine to resolve on each tick.
fn sugar(inputs: &mut Value) -> Result<Vec<Option<UiDir>>, AgentError> {
    match inputs {
        Value::Object(_) => Ok(vec![sugar_one(inputs)?]),
        Value::Array(items) => items.iter_mut().map(sugar_one).collect(),
        _ => Ok(Vec::new()),
    }
}

fn sugar_one(item: &mut Value) -> Result<Option<UiDir>, AgentError> {
    let Some(ui) = item.get_mut("ui") else {
        return Ok(None);
    };
    if let Some(dir) = ui.get("navigate") {
        let found = DIRS.iter().find(|(name, _)| Some(*name) == dir.as_str());
        let Some(&(_, dir)) = found else {
            let valid = DIRS.iter().map(|(n, _)| n.to_string()).collect();
            return Err(bad(format!("navigate takes a direction, not {dir}"), valid));
        };
        if let Some(object) = item.as_object_mut() {
            object.remove("ui");
        }
        return Ok(Some(dir));
    }
    let Some(object) = ui.as_object_mut() else {
        return Ok(None);
    };
    for (form, value) in object.iter_mut() {
        let ids: Vec<&mut Value> = match (form.as_str(), value) {
            ("focus" | "activate" | "alternate", v) => vec![v],
            ("set" | "text", Value::Array(a)) => a.iter_mut().take(1).collect(),
            ("move", Value::Array(a)) => a.iter_mut().take(2).collect(),
            _ => Vec::new(),
        };
        for id in ids {
            if let Value::String(name) = id {
                let Some(widget) = ui::named(name) else {
                    let message = format!("{name:?} does not name a widget as key or key#index");
                    return Err(bad(message, Vec::new()));
                };
                *id = Value::from(widget.0);
            }
        }
    }
    Ok(None)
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
