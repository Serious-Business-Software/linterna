use agent::{Engine, NoProgress, parse_command};
use serde_json::{Value, json};

fn run(e: &mut Engine, line: Value) -> Value {
    let answer = e
        .execute(parse_command(&line.to_string()).unwrap(), &NoProgress)
        .unwrap();
    serde_json::to_value(answer).unwrap()
}

#[test]
fn agent_branch_with_scene3d_override_replays_and_seeks_cleanly() {
    let mut e = Engine::new(app::registry::agent_registry_with_previews());
    let source = run(
        &mut e,
        json!({"command": "open", "game": "arena_3d", "seed": 1}),
    )["session"]
        .clone();
    run(
        &mut e,
        json!({"command": "step", "session": source, "ticks": 60}),
    );
    let source_hash = run(&mut e, json!({"command": "hash", "session": source}))["hash"].clone();

    let branched = run(
        &mut e,
        json!({
            "command": "branch", "session": source, "until": 60, "keep": true,
            "sets": ["/scene/nodes/door_blocker/pos/1=\"0.5\""]
        }),
    );
    let branch = branched["session"].clone();
    assert!(
        branch.is_string(),
        "keep: true leaves a session: {branched}"
    );

    let mut blocker_y = |session: &Value| {
        run(
            &mut e,
            json!({"command": "state", "session": session, "pointer": "/door_blocker/local/1"}),
        )["value"]
            .clone()
    };
    assert_eq!(blocker_y(&branch), json!(1 << 15));
    assert_eq!(blocker_y(&source), json!(6 << 16));

    let h60 = run(&mut e, json!({"command": "hash", "session": branch}));
    assert_eq!(
        (&h60["tick"], &h60["hash"]),
        (&json!(60), &branched["branch_hash"])
    );
    assert_ne!(h60["hash"], source_hash);
    run(
        &mut e,
        json!({"command": "seek", "session": branch, "tick": 10}),
    );
    let again = run(
        &mut e,
        json!({"command": "seek", "session": branch, "tick": 60}),
    );
    assert_eq!(again["hash"], h60["hash"]);
}
