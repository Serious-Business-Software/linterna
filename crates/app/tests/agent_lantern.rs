//! Lantern is in the agent registry: the engine opens it, steps the bot, and reads its state.

use agent::{Engine, NoProgress, parse_command};
use serde_json::Value;

fn run(engine: &mut Engine, line: &str) -> Value {
    let cmd = parse_command(line).unwrap_or_else(|e| panic!("{line}: {e}"));
    let response = engine
        .execute(cmd, &NoProgress)
        .unwrap_or_else(|e| panic!("{line}: {e}"));
    serde_json::to_value(response).unwrap()
}

#[test]
fn the_agent_registry_lists_lantern_after_pong() {
    let names: Vec<&str> = app::registry::agent_registry()
        .entries
        .iter()
        .map(|e| e.name)
        .collect();
    assert_eq!(names, vec!["pong", "lantern"]);
}

#[test]
fn the_agent_engine_plays_lantern_like_the_command_line() {
    let root = std::env::temp_dir().join(format!("linterna-agent-lantern-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let mut engine = Engine::with_root(app::registry::agent_registry(), &root).unwrap();
    let opened = run(
        &mut engine,
        r#"{"command": "open", "game": "lantern", "seed": 1, "sets": ["/bot=true"]}"#,
    );
    let session = opened["session"].as_str().unwrap().to_string();
    let stepped = run(
        &mut engine,
        &format!(r#"{{"command": "step", "session": "{session}", "ticks": 600}}"#),
    );
    // The same hash `linterna game-run lantern --ticks 600 --set /bot=true` prints.
    assert_eq!(stepped["hash"], "e8aecd14507a9b7f");
    let phase = run(
        &mut engine,
        &format!(r#"{{"command": "state", "session": "{session}", "pointer": "/phase"}}"#),
    );
    assert_eq!(phase["value"], "Escaped");
    let _ = std::fs::remove_dir_all(&root);
}
