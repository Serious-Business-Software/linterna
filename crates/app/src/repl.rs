//! `linterna repl`: reads one JSON command per line and writes one JSON line per command, until end of input.

use agent::{AgentError, Engine, ErrorCode, NoProgress, parse_command};
use serde_json::{Value, json};
use std::io::{BufRead, Write};
use std::path::Path;

/// The answer to one command line: `{"ok": true, ...response}` or `{"ok": false, "error": {...}}`. `verify`'s answer
/// keeps its own `ok`, so a replay that diverges is `{"ok": false, "response": "verified", ...}` with no `error`.
pub fn answer(engine: &mut Engine, line: &str) -> Value {
    let result = parse_command(line)
        .and_then(|cmd| engine.execute(cmd, &NoProgress))
        .and_then(|response| {
            serde_json::to_value(&response).map_err(|e| AgentError {
                code: ErrorCode::Io,
                message: format!("cannot write the response as JSON: {e}"),
                valid: Vec::new(),
            })
        });
    match result {
        // `verify`'s answer has its own `ok` (whether the replay verifies), which must not be overwritten; a failed
        // command is always told apart by its `error`.
        Ok(mut value) => {
            if let Some(map) = value.as_object_mut() {
                map.entry("ok").or_insert(true.into());
            }
            value
        }
        Err(e) => json!({"ok": false, "error": e}),
    }
}

/// Runs commands from `input` against one engine over every registered game, with its files kept inside `root`,
/// answering each on `out`. Blank lines
/// are skipped. A failed command, or a line that is not UTF-8, is answered and the loop goes on; only a read or write
/// failure ends it early.
pub fn run_repl(root: &Path, input: impl BufRead, out: impl Write) -> anyhow::Result<()> {
    run_repl_with_registry(root, input, out, crate::registry::agent_registry())
}

pub(crate) fn run_repl_with_registry(
    root: &Path,
    mut input: impl BufRead,
    mut out: impl Write,
    registry: agent::Registry,
) -> anyhow::Result<()> {
    let mut engine =
        Engine::with_root(registry, root)?.with_goals_source(crate::goals_cmd::git_source);
    let mut bytes = Vec::new();
    loop {
        bytes.clear();
        if input.read_until(b'\n', &mut bytes)? == 0 {
            return Ok(());
        }
        let reply = match std::str::from_utf8(&bytes) {
            Ok(line) if line.trim().is_empty() => continue,
            Ok(line) => answer(&mut engine, line.trim_end_matches(['\n', '\r'])),
            Err(e) => {
                let error = AgentError {
                    code: ErrorCode::BadInputs,
                    message: format!("the command line is not valid UTF-8: {e}"),
                    valid: Vec::new(),
                };
                json!({"ok": false, "error": error})
            }
        };
        writeln!(out, "{reply}")?;
        out.flush()?;
    }
}
