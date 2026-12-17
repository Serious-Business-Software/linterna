//! Skeletal animation contract test 26 (rule 28): the agent reaches `skel_demo` through the app registry, steps it,
//! reads its bones and captures it.

use agent::{Engine, NoProgress, parse_command};
use serde_json::Value;

fn run(engine: &mut Engine, line: &str) -> Value {
    let cmd = parse_command(line).unwrap_or_else(|e| panic!("{line}: {e}"));
    let response = engine
        .execute(cmd, &NoProgress)
        .unwrap_or_else(|e| panic!("{line}: {e}"));
    serde_json::to_value(response).expect("a JSON response")
}

#[test]
fn agent_reaches_the_demo() {
    let root = std::env::temp_dir().join(format!("linterna-skel-demo-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("a root");
    let registry = app::registry::agent_registry_with_previews();
    let mut engine = Engine::with_root(registry, &root).expect("an engine");
    let opened = run(
        &mut engine,
        r#"{"command": "open", "game": "skel_demo", "seed": 1}"#,
    );
    let session = opened["session"].as_str().expect("a session").to_string();
    let stepped = run(
        &mut engine,
        &format!(r#"{{"command": "step", "session": "{session}", "ticks": 120}}"#),
    );
    assert_eq!(stepped["tick"], 120);
    let bones = run(
        &mut engine,
        &format!(r#"{{"command": "state", "session": "{session}", "pointer": "/hero/bones"}}"#),
    );
    let bones = bones["value"].as_object().expect("bones by name");
    for name in ["root", "arm", "foot_l", "reach"] {
        assert!(bones[name]["y"].is_i64(), "{name}: {bones:?}");
    }
    let captured = run(
        &mut engine,
        &format!(r#"{{"command": "capture", "session": "{session}", "size": [160, 90]}}"#),
    );
    let path = captured["path"].as_str().expect("a path");
    assert!(std::fs::metadata(path).expect("a PNG").len() > 0);
    let _ = std::fs::remove_dir_all(&root);
}
