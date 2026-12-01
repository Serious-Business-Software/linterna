//! `linterna repl`: reads one JSON command per line and writes one JSON line per command, until end of input.

use agent::{AgentError, Engine, ErrorCode, NoProgress, parse_command};
use serde_json::{Value, json};
use std::io::{BufRead, Write};

/// The answer to one command line: `{"ok": true, ...response}` or `{"ok": false, "error": {...}}`.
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
        Ok(mut value) => {
            value["ok"] = true.into();
            value
        }
        Err(e) => json!({"ok": false, "error": e}),
    }
}

/// Runs commands from `input` against one engine over every registered game, answering each on `out`. Blank lines
/// are skipped. A failed command is answered and the loop goes on; only a read or write failure ends it early.
pub fn run_repl(input: impl BufRead, mut out: impl Write) -> anyhow::Result<()> {
    let mut engine = Engine::new(crate::registry::agent_registry());
    for line in input.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        writeln!(out, "{}", answer(&mut engine, &line))?;
        out.flush()?;
    }
    Ok(())
}
